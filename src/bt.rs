use std::{
    collections::HashMap,
    mem::size_of,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::GUID,
    Win32::{
        Devices::{Bluetooth::*, DeviceAndDriverInstallation::*, Properties::*},
        Foundation::DEVPROPKEY,
    },
};

const BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};

// PKEY_Devices_BatteryLife. Windows reserves 101 and above for unknown.
const DEVICE_BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x49cd1f76_5626_4b17_a4e8_18b4aa1a2213),
    pid: 10,
};

fn percentage(ty: u32, value: u8) -> Option<u8> {
    (ty == DEVPROP_TYPE_BYTE && value <= 100).then_some(value)
}

#[derive(Debug)]
struct Reading {
    kind: Option<&'static str>,
    container: Option<[u8; 16]>,
    name: String,
    rank: usize,
    level: u8,
}

fn add_reading(readings: &mut Vec<Reading>, next: Reading) {
    // Bluetooth audio and HID services can expose the same physical battery.
    // Keep distinct peripherals even when they share a marketing name.
    if let Some(id) = next.container {
        if let Some(prev) = readings.iter_mut().find(|r| r.container == Some(id)) {
            let kind = prev.kind.or(next.kind);
            if next.rank < prev.rank { *prev = next; }
            prev.kind = kind;
            return;
        }
    }
    readings.push(next);
}

// Some headset drivers publish the level on a System-class service node.
// Check every present device class, without opening any Bluetooth connection.
#[derive(Default)]
pub struct Scanner {
    levels: HashMap<u32, u8>,
}

fn remember_level(levels: &mut HashMap<u32, u8>, id: u32, connected: bool, level: Option<u8>) -> Option<u8> {
    if !connected {
        levels.remove(&id);
        return None;
    }
    if let Some(level) = level { levels.insert(id, level); }
    levels.get(&id).copied()
}

pub unsafe fn classic_connections() -> HashMap<u64, bool> {
    let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnAuthenticated: 1, fReturnRemembered: 1, fReturnConnected: 1,
        ..Default::default()
    };
    let mut device = BLUETOOTH_DEVICE_INFO {
        dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default()
    };
    let mut states = HashMap::new();
    let search = BluetoothFindFirstDevice(&params, &mut device);
    if !search.is_null() {
        loop {
            let connected = device.fConnected != 0;
            states.entry(device.Address.Anonymous.ullLong).and_modify(|v| *v |= connected).or_insert(connected);
            if BluetoothFindNextDevice(search, &mut device) == 0 { break; }
        }
        BluetoothFindDeviceClose(search);
    }
    states
}

fn classic_address(id: &str) -> Option<u64> {
    let hex = id.strip_prefix(r"BTHENUM\DEV_")?.split('\\').next()?;
    (hex.len() == 12).then(|| u64::from_str_radix(hex, 16).ok()).flatten()
}

pub unsafe fn connected(mut node: u32, classic: &HashMap<u64, bool>) -> bool {
    loop {
        let mut ty = 0;
        let mut value = 0u8;
        let mut size = 1u32;
        if CM_Get_DevNode_PropertyW(node, &DEVPKEY_DeviceContainer_IsConnected, &mut ty, &mut value, &mut size, 0) == CR_SUCCESS
            && ty == DEVPROP_TYPE_BOOLEAN && value == 0 {
            return false;
        }
        let mut id = [0u16; 256];
        if CM_Get_Device_IDW(node, id.as_mut_ptr(), id.len() as u32, 0) == CR_SUCCESS {
            let end = id.iter().position(|&n| n == 0).unwrap_or(id.len());
            let id = String::from_utf16_lossy(&id[..end]).to_ascii_uppercase();
            if let Some(address) = classic_address(&id) {
                if let Some(&state) = classic.get(&address) { return state; }
            }
        }
        let mut parent = 0;
        if CM_Get_Parent(&mut parent, node, 0) != CR_SUCCESS || parent == node { return true; }
        node = parent;
    }
}

#[test]
fn disconnected_reading_cannot_reappear_from_cache() {
    let mut readings = HashMap::new();
    assert_eq!(remember_level(&mut readings, 1, true, Some(77)), Some(77));
    assert_eq!(remember_level(&mut readings, 1, true, None), Some(77));
    assert_eq!(remember_level(&mut readings, 1, false, Some(77)), None);
    assert_eq!(remember_level(&mut readings, 1, true, None), None);
    assert_eq!(remember_level(&mut readings, 1, true, Some(75)), Some(75));
    assert_eq!(classic_address(r"BTHENUM\DEV_0123456789AB\instance"), Some(0x0123456789ab));
    assert_eq!(classic_address(r"BTHLE\DEV_0123456789AB\instance"), None);
}

impl Scanner {
pub fn scan(&mut self, classic: &HashMap<u64, bool>) -> Option<Vec<super::Reading>> {
    let mut readings = Vec::new();
    unsafe {
        let set =
            SetupDiGetClassDevsW(null(), null(), null_mut(), DIGCF_PRESENT | DIGCF_ALLCLASSES);
        if set == -1 {
            return None;
        }
        let mut info = SP_DEVINFO_DATA {
            cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        let mut present = std::collections::HashSet::new();
        for index in 0.. {
            if SetupDiEnumDeviceInfo(set, index, &mut info) == 0 {
                break;
            }
            let mut ty = 0;
            let level = [BATTERY, DEVICE_BATTERY].iter().find_map(|key| {
                let mut value = 0u8;
                let ok = SetupDiGetDevicePropertyW(set, &info, key, &mut ty, &mut value, 1, null_mut(), 0);
                if ok == 0 { return None; }
                percentage(ty, value)
            });
            if level.is_none() && !self.levels.contains_key(&info.DevInst) { continue; }
            let online = connected(info.DevInst, classic);
            let Some(level) = remember_level(&mut self.levels, info.DevInst, online, level) else { continue; };
            present.insert(info.DevInst);
            let mut id = [0u8; 16];
            let container = (SetupDiGetDevicePropertyW(set, &info, &DEVPKEY_Device_ContainerId,
                &mut ty, id.as_mut_ptr(), 16, null_mut(), 0) != 0
                && ty == DEVPROP_TYPE_GUID && id != [0; 16]).then_some(id);
            let (rank, name) = [
                DEVPKEY_DeviceContainer_FriendlyName,
                DEVPKEY_Device_FriendlyName,
                DEVPKEY_Device_BusReportedDeviceDesc,
                DEVPKEY_DeviceContainer_ModelName,
                DEVPKEY_NAME,
                DEVPKEY_Device_DeviceDesc,
            ]
            .iter()
            .enumerate()
            .find_map(|(rank, key)| {
                let mut buf = [0u16; 512];
                if SetupDiGetDevicePropertyW(
                    set,
                    &info,
                    key,
                    &mut ty,
                    buf.as_mut_ptr().cast(),
                    size_of::<[u16; 512]>() as u32,
                    null_mut(),
                    0,
                ) == 0
                    || ty != DEVPROP_TYPE_STRING
                {
                    return None;
                }
                let len = buf.iter().position(|&n| n == 0)?;
                let name = String::from_utf16_lossy(&buf[..len]).trim().to_owned();
                (!name.is_empty()).then_some((rank, name))
            })
            .unwrap_or_else(|| (usize::MAX, "Battery device".into()));
            let mut ids = [0u16; 1024];
            let kind = if SetupDiGetDevicePropertyW(set, &info, &DEVPKEY_Device_HardwareIds,
                &mut ty, ids.as_mut_ptr().cast(), 2048, null_mut(), 0) != 0 && ty == DEVPROP_TYPE_STRING_LIST {
                super::peripheral::windows_id(&String::from_utf16_lossy(&ids))
            } else { None };
            let kind = kind.or_else(|| super::peripheral::by_name(&name)).or(match info.ClassGuid.data1 {
                0x4d36e96b => Some("keyboard"),
                0x4d36e96f => Some("mouse"),
                _ => None,
            });
            add_reading(&mut readings, Reading { container, name, rank, level, kind });
        }
        self.levels.retain(|id, _| present.contains(id));
        SetupDiDestroyDeviceInfoList(set);
    }
    readings.sort_by(|a, b| (&a.name, a.container).cmp(&(&b.name, b.container)));
    Some(readings.into_iter().map(|r| (r.name, r.level, r.kind.unwrap_or("device"), "Connected")).collect())
}

}

#[test]
fn battery_percentage_rejects_unknown_and_invalid_types() {
    for level in 0..=100 { assert_eq!(percentage(DEVPROP_TYPE_BYTE, level), Some(level)); }
    for level in 101..=255 { assert_eq!(percentage(DEVPROP_TYPE_BYTE, level), None); }
    assert_eq!(percentage(DEVPROP_TYPE_BOOLEAN, 1), None);
}

#[test]
fn service_duplicates_use_best_name_without_merging_matching_models() {
    let mut readings = Vec::new();
    for (id, name, rank) in [(1, "Battery service", 4), (1, "Headset", 0), (2, "Headset", 0)] {
        add_reading(&mut readings, Reading { container: Some([id; 16]), name: name.into(), rank, level: 76, kind: None });
    }
    assert_eq!(readings.len(), 2);
    assert!(readings.iter().all(|r| r.name == "Headset"));
}
