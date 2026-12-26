use std::{
    mem::size_of,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::GUID,
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, Properties::*},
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
        if let Some(prev) = readings.iter_mut().find(|r| r.container == Some(id) && r.level == next.level) {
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
pub fn scan() -> Vec<super::Reading> {
    let mut readings = Vec::new();
    unsafe {
        let set =
            SetupDiGetClassDevsW(null(), null(), null_mut(), DIGCF_PRESENT | DIGCF_ALLCLASSES);
        if set == -1 {
            return Vec::new();
        }
        let mut info = SP_DEVINFO_DATA {
            cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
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
            let Some(level) = level else { continue; };
            let mut connected = 0u8;
            if SetupDiGetDevicePropertyW(set, &info, &DEVPKEY_DeviceContainer_IsConnected,
                &mut ty, &mut connected, 1, null_mut(), 0) != 0
                && ty == DEVPROP_TYPE_BOOLEAN && connected == 0 {
                continue;
            }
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
        SetupDiDestroyDeviceInfoList(set);
    }
    readings.sort_by(|a, b| (&a.name, a.container).cmp(&(&b.name, b.container)));
    readings.into_iter().map(|r| (r.name, r.level, r.kind.unwrap_or("device"), "Connected")).collect()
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
