//! Read only battery values declared in a standard HID feature descriptor.
use std::{cell::RefCell, collections::{HashMap, HashSet}, ptr::{null, null_mut}, time::{Duration, Instant}};
use windows_sys::Win32::{
    Devices::{HumanInterfaceDevice::*, DeviceAndDriverInstallation::*, Properties::*},
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
};

thread_local! {
    static LAST: RefCell<HashMap<String, super::Reading>> = RefCell::new(HashMap::new());
    static UNSUPPORTED: RefCell<HashMap<String, Instant>> = RefCell::new(HashMap::new());
}

struct Device(HANDLE, PHIDP_PREPARSED_DATA);

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            if self.1 != 0 { HidD_FreePreparsedData(self.1); }
            CloseHandle(self.0);
        }
    }
}

fn battery_usage(cap: &HIDP_VALUE_CAPS) -> Option<u16> {
    let usage = match cap.UsagePage {
        HID_USAGE_PAGE_GENERIC_DEVICE => HID_USAGE_GENERIC_DEVICE_BATTERY_STRENGTH,
        HID_USAGE_PAGE_DIGITIZER => HID_USAGE_DIGITIZER_BATTERY_STRENGTH,
        0x85 => 0x64, // Battery System / Relative State of Charge
        _ => return None,
    };
    if !cap.IsAbsolute || cap.IsAlias || cap.LogicalMin != 0 || cap.LogicalMax < 2 {
        return None;
    }
    if cap.UsagePage == 0x85 && cap.LogicalMax != 100 { return None; }
    // IsRange determines which member of the Windows capability union is valid.
    let matches = unsafe {
        if cap.IsRange {
            let range = cap.Anonymous.Range;
            (range.UsageMin..=range.UsageMax).contains(&usage)
        } else {
            cap.ReportCount == 1 && cap.Anonymous.NotRange.Usage == usage
        }
    };
    matches.then_some(usage)
}

fn percentage(raw: u32, max: i32) -> Option<u8> {
    if max < 2 || raw > max as u32 { return None; }
    let limit = max as u64;
    Some(((raw as u64 * 100 + limit / 2) / limit) as u8)
}

// Err denotes a descriptor with no supported battery fields. Transport errors
// are transient and should be retried on the next scan.
fn read(path: &str) -> Result<Option<u8>, ()> {
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let handle = CreateFileW(wide.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(), OPEN_EXISTING, 0, null_mut());
        if handle == INVALID_HANDLE_VALUE { return Ok(None); }
        let mut device = Device(handle, 0);
        if !HidD_GetPreparsedData(handle, &mut device.1) { return Ok(None); }
        let mut caps = HIDP_CAPS::default();
        if HidP_GetCaps(device.1, &mut caps) != HIDP_STATUS_SUCCESS { return Ok(None); }
        let mut count = caps.NumberFeatureValueCaps;
        let len = caps.FeatureReportByteLength as usize;
        if count == 0 || len < 2 { return Err(()); }
        let mut values = vec![HIDP_VALUE_CAPS::default(); count as usize];
        if HidP_GetValueCaps(HidP_Feature, values.as_mut_ptr(), &mut count, device.1) != HIDP_STATUS_SUCCESS {
            return Ok(None);
        }
        let mut supported = false;
        for cap in values.iter().take(count as usize) {
            let Some(usage) = battery_usage(cap) else { continue };
            supported = true;
            let mut report = vec![0u8; len];
            report[0] = cap.ReportID;
            if !HidD_GetFeature(handle, report.as_mut_ptr().cast(), len as u32)
                || report[0] != cap.ReportID { continue; }
            let mut raw = 0;
            if HidP_GetUsageValue(HidP_Feature, cap.UsagePage, cap.LinkCollection, usage,
                &mut raw, device.1, report.as_ptr(), len as u32) == HIDP_STATUS_SUCCESS {
                if let Some(level) = percentage(raw, cap.LogicalMax) { return Ok(Some(level)); }
            }
        }
        if supported { Ok(None) } else { Err(()) }
    }
}

// Sony extended input reports. Short Bluetooth reports omit the battery.
// Layout reference: drivers/hid/hid-playstation.c in the Linux kernel.
fn controller_battery(pid: u16, report: &[u8]) -> Option<(u8, &'static str)> {
    let (offset, dualsense) = match (pid, *report.first()?, report.len()) {
        (0x05c4 | 0x09cc, 1, 64) => (30, false),
        (0x05c4 | 0x09cc, 0x11, 78) => (32, false),
        (0x0ce6 | 0x0df2, 1, 64) => (53, true),
        (0x0ce6 | 0x0df2, 0x31, 78) => (54, true),
        _ => return None,
    };
    let status = report[offset];
    let level = status & 15;
    let rounded = (level * 10 + 5).min(100);
    if dualsense {
        return match status >> 4 {
            0 if level <= 10 => Some((rounded, "On battery")),
            1 if level <= 10 => Some((rounded, "Charging")),
            2 => Some((100, "Fully charged")),
            _ => None,
        };
    }
    let plugged_in = status & 0x10 != 0;
    match (plugged_in, level) {
        (true, 11) => Some((100, "Fully charged")),
        (true, 0..=10) => Some((rounded, "Charging")),
        (false, 0..=10) => Some((rounded, "On battery")),
        _ => None,
    }
}


#[cfg(test)]
pub fn scan_api(api: &hidapi::HidApi) -> Vec<super::Reading> {
    scan_with_presence(api, &unsafe { super::bt::classic_connections() })
}

unsafe fn interface_connected(path: &str, classic: &HashMap<u64, bool>) -> bool {
    let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let mut id = [0u16; 512];
    let mut ty = 0;
    let mut bytes = (id.len() * 2) as u32;
    if CM_Get_Device_Interface_PropertyW(path.as_ptr(), &DEVPKEY_Device_InstanceId, &mut ty,
        id.as_mut_ptr().cast(), &mut bytes, 0) != CR_SUCCESS || ty != DEVPROP_TYPE_STRING {
        return true;
    }
    let mut node = 0;
    if CM_Locate_DevNodeW(&mut node, id.as_mut_ptr(), CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS { return false; }
    super::bt::connected(node, classic)
}

pub fn scan_with_presence(api: &hidapi::HidApi, classic: &HashMap<u64, bool>) -> Vec<super::Reading> {
    let now = Instant::now();
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    LAST.with(|last| UNSUPPORTED.with(|cache| {
        let mut last = last.borrow_mut();
        let mut present = HashSet::new();
        let mut cache = cache.borrow_mut();
        cache.retain(|_, time| now.duration_since(*time) < Duration::from_secs(60));
        for info in api.device_list() {
            let Ok(path) = info.path().to_str() else { continue };
            if !unsafe { interface_connected(path, classic) } { continue; }
            present.insert(path);
            let model = super::peripheral::model(info.vendor_id(), info.product_id());
            let name = info.product_string().map(str::trim).filter(|s| !s.is_empty())
                .or_else(|| model.map(|m| m.0)).unwrap_or("HID device");
            let identity = (info.vendor_id(), info.product_id(), info.serial_number(), name);
            if seen.contains(&identity) { continue; }
            if info.vendor_id() == 0x054c && model.is_some_and(|m| m.1 == "controller")
                && (info.usage_page(), info.usage()) == (1, 5) {
                let mut packet = [0u8; 128];
                if let Ok(len) = info.open_device(api).and_then(|d| d.read_timeout(&mut packet, 40)) {
                    if let Some((level, status)) = controller_battery(info.product_id(), &packet[..len]) {
                        seen.insert(identity);
                        let row = (name.to_owned(), level, "controller", status);
                        last.insert(path.to_owned(), row.clone());
                        rows.push(row);
                        continue;
                    }
                }
            }
            match if cache.contains_key(path) { Ok(None) } else { read(path) } {
                Ok(Some(level)) => {
                    seen.insert(identity);
                    let kind = model.map(|m| m.1)
                        .or_else(|| super::peripheral::by_name(name))
                        .or_else(|| super::peripheral::usage(info.usage_page(), info.usage()))
                        .unwrap_or("device");
                    let row = (name.to_owned(), level, kind, "Connected");
                    last.insert(path.to_owned(), row.clone());
                    rows.push(row);
                }
                Ok(None) => { if let Some(row) = last.get(path) { seen.insert(identity); rows.push(row.clone()); } }
                Err(()) => { cache.insert(path.to_owned(), now); if let Some(row) = last.get(path) { seen.insert(identity); rows.push(row.clone()); } }
            }
        }
        last.retain(|path, _| present.contains(path.as_str()));
        cache.retain(|path, _| present.contains(path.as_str()));
    }));
    rows
}

#[test]
fn controller_battery_requires_recognized_report() {
    let mut packet = [0; 78];
    packet[0] = 0x31;
    packet[54] = 0x17;
    assert_eq!(controller_battery(0x0ce6, &packet), Some((75, "Charging")));
    assert_eq!(controller_battery(0x0ce6, &packet[..10]), None);
    packet[54] = 0xf0;
    assert_eq!(controller_battery(0x0ce6, &packet), None);
    packet[0] = 1;
    packet[30] = 0x1b;
    assert_eq!(controller_battery(0x09cc, &packet[..64]), Some((100, "Fully charged")));
    packet[30] = 0x0a;
    assert_eq!(controller_battery(0x09cc, &packet[..64]), Some((100, "On battery")));
    packet[0] = 0x11;
    packet[32] = 0x10;
    assert_eq!(controller_battery(0x05c4, &packet), Some((5, "Charging")));
    packet[0] = 1;
    packet[53] = 0x20;
    assert_eq!(controller_battery(0x0df2, &packet[..64]), Some((100, "Fully charged")));
    assert_eq!(controller_battery(0x9999, &packet[..64]), None);
}

#[test]
fn standard_battery_fields_only() {
    let mut cap = HIDP_VALUE_CAPS {
        UsagePage: 6, IsAbsolute: true, LogicalMax: 100, ReportCount: 1, ..Default::default()
    };
    cap.Anonymous.NotRange.Usage = 0x20;
    assert_eq!(battery_usage(&cap), Some(0x20));
    cap.UsagePage = 0xff00;
    assert_eq!(battery_usage(&cap), None);
    cap.UsagePage = 0x85;
    cap.Anonymous.NotRange.Usage = 0x64;
    assert_eq!(battery_usage(&cap), Some(0x64));
    cap.LogicalMax = 255;
    assert_eq!(battery_usage(&cap), None);
    assert_eq!(percentage(128, 255), Some(50));
    assert_eq!(percentage(255, 100), None);
    assert_eq!(percentage(0, 100), Some(0));
}
