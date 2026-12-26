use std::{os::windows::ffi::OsStrExt, path::Path, ptr::null_mut};
use windows_sys::{w, Win32::System::Registry::*};

pub fn set(enabled: bool) -> Result<(), u32> {
    let exe = if enabled { Some(std::env::current_exe().map_err(|_| 1u32)?) } else { None };
    set_at(enabled, exe.as_deref())
}

pub fn set_at(enabled: bool, exe: Option<&Path>) -> Result<(), u32> {
    unsafe {
        let mut key = null_mut();
        let path = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let status = if enabled {
            RegCreateKeyExW(HKEY_CURRENT_USER, path, 0, null_mut(), 0, KEY_SET_VALUE,
                null_mut(), &mut key, null_mut())
        } else {
            RegOpenKeyExW(HKEY_CURRENT_USER, path, 0, KEY_SET_VALUE, &mut key)
        };
        if !enabled && status == 2 { return Ok(()); }
        if status != 0 { return Err(status); }
        let result = if enabled {
            let Some(exe) = exe else { RegCloseKey(key); return Err(1); };
            let mut command = vec![b'"' as u16];
            command.extend(exe.as_os_str().encode_wide());
            command.extend("\" --background".encode_utf16());
            command.push(0);
            RegSetValueExW(key, w!("Batterino"), 0, REG_SZ, command.as_ptr().cast(), (command.len() * 2) as u32)
        } else {
            match RegDeleteValueW(key, w!("Batterino")) { 2 => 0, code => code }
        };
        RegCloseKey(key);
        if result == 0 { Ok(()) } else { Err(result) }
    }
}
