use super::{close_running_app, install_dir, known_folder, startup};
use std::{os::windows::process::CommandExt, process::{Child, Command, Stdio}, path::Path, ptr::null_mut, time::Duration};
use windows_sys::{core::w, Win32::{System::Registry::*, UI::{Shell::{FOLDERID_Desktop, FOLDERID_Programs}, WindowsAndMessaging::*}}};

const KEY: *const u16 = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Batterino");

unsafe fn read_value(key: HKEY, name: *const u16) -> Result<Option<(u32, Vec<u8>)>, u32> {
    let (mut value_type, mut size) = (0, 0);
    let status = RegQueryValueExW(key, name, null_mut(), &mut value_type, null_mut(), &mut size);
    match status {
        2 => return Ok(None),
        0 => {}
        _ => return Err(status),
    }
    // Batterino's uninstall entry stores small strings and DWORDs only.
    if size > 65536 { return Err(13); }
    let mut value = vec![0; size as usize];
    let status = RegQueryValueExW(key, name, null_mut(), &mut value_type, value.as_mut_ptr(), &mut size);
    if status != 0 { return Err(status); }
    value.truncate(size as usize);
    Ok(Some((value_type, value)))
}

pub fn register(dir: &Path) -> Result<(), String> {
    unsafe {
        let mut key = null_mut();
        let mut disposition = 0;
        let status = RegCreateKeyExW(HKEY_CURRENT_USER, KEY, 0, null_mut(), 0,
            KEY_QUERY_VALUE | KEY_SET_VALUE, null_mut(), &mut key, &mut disposition);
        if status != 0 { return Err(format!("Could not register the uninstaller. Windows error {status}.")); }

        let command = format!("\"{}\" --uninstall", dir.join("Uninstall.exe").display());
        let icon = dir.join("Batterino.exe").to_string_lossy().into_owned();
        let install_location = dir.to_string_lossy().into_owned();
        let mut values: Vec<_> = [
            (w!("DisplayName"), "Batterino"), (w!("DisplayVersion"), env!("CARGO_PKG_VERSION")),
            (w!("Publisher"), "Batterino"), (w!("DisplayIcon"), icon.as_str()),
            (w!("UninstallString"), command.as_str()),
            (w!("InstallLocation"), install_location.as_str()),
        ].into_iter().map(|(name, value)| {
            let bytes = value.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect::<Vec<_>>();
            (name, REG_SZ, bytes)
        }).collect();
        for name in [w!("NoModify"), w!("NoRepair")] {
            values.push((name, REG_DWORD, 1u32.to_le_bytes().to_vec()));
        }
        let previous = values.iter().map(|(name, _, _)| read_value(key, *name)).collect::<Result<Vec<_>, _>>();
        let mut changed = 0;
        let result = previous.as_ref().map_err(|status| *status).and_then(|_| {
            for (name, kind, value) in &values {
                let status = RegSetValueExW(key, *name, 0, *kind, value.as_ptr(), value.len() as u32);
                if status != 0 { return Err(status); }
                changed += 1;
            }
            Ok(())
        });

        let mut rollback_failed = false;
        if result.is_err() && disposition != REG_CREATED_NEW_KEY {
            if let Ok(previous) = previous {
                for ((name, _, _), old) in values.iter().zip(previous).take(changed) {
                    let status = match old {
                        Some((kind, value)) => RegSetValueExW(key, *name, 0, kind, value.as_ptr(), value.len() as u32),
                        None => RegDeleteValueW(key, *name),
                    };
                    rollback_failed |= status != 0;
                }
            }
        }
        RegCloseKey(key);
        if result.is_err() && disposition == REG_CREATED_NEW_KEY {
            rollback_failed |= RegDeleteKeyW(HKEY_CURRENT_USER, KEY) != 0;
        }
        result.map_err(|status| {
            let detail = if rollback_failed { " The previous Apps entry could not be fully restored." } else { "" };
            format!("Could not register the uninstaller. Windows error {status}.{detail}")
        })
    }
}

unsafe fn message(text: &str, flags: u32) -> i32 {
    let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    MessageBoxW(null_mut(), text.as_ptr(), w!("Batterino"), flags)
}

/// Queue removal of the installed uninstaller after its process releases the
/// image. Paths in the shell command are fixed and relative to Programs.
fn finish_after_exit(programs: &Path) -> Result<Child, String> {
    use windows_sys::Win32::UI::Shell::FOLDERID_System;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
    let system = unsafe { known_folder(&FOLDERID_System)? };
    Command::new(system.join("cmd.exe"))
        .current_dir(programs)
        .env("BATTERINO_SYSTEM_PING", system.join("ping.exe"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .args(["/d", "/v:off", "/c"])
        .raw_arg(r#"for /L %i in (1,1,15) do @if exist Batterino\Uninstall.exe (del /f /q Batterino\Uninstall.exe 2>nul & if exist Batterino\Uninstall.exe "%BATTERINO_SYSTEM_PING%" -n 2 127.0.0.1 >nul) & rmdir Batterino 2>nul"#)
        .spawn().map_err(|error| error.to_string())
}

fn remove_file_with_retry(path: &Path) -> Result<(), String> {
    for attempt in 0..20 {
        match std::fs::remove_file(path) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) if attempt == 19 => return Err(format!("Could not remove {}. Close Batterino and try again. {error}", path.display())),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    unreachable!()
}

pub unsafe fn start(remove_settings: bool) -> bool {
    if let Err(error) = close_running_app() {
        message(error, MB_OK | MB_ICONERROR);
        return false;
    }
    let result = (|| -> Result<(), String> {
        let dir = install_dir()?;
        let uninstaller = dir.join("Uninstall.exe");
        let current = std::env::current_exe().map_err(|err| err.to_string())?;
        let current = current.canonicalize().map_err(|err| err.to_string())?;
        let deleting_self = uninstaller.canonicalize().is_ok_and(|path| path == current);
        remove_file_with_retry(&dir.join("Batterino.exe"))?;
        if !deleting_self { remove_file_with_retry(&uninstaller)?; }
        if let Err(status) = startup::set_at(false, None) {
            message(&format!("Could not clear Start at login. Windows error {status}."), MB_OK | MB_ICONWARNING);
        }
        if remove_settings && super::settings::remove_saved().is_err() {
            message("Batterino was removed, but saved settings could not be fully deleted.", MB_OK | MB_ICONWARNING);
        }
        for folder in [FOLDERID_Desktop, FOLDERID_Programs] {
            if let Ok(path) = known_folder(&folder) { let _ = std::fs::remove_file(path.join("Batterino.lnk")); }
        }
        if deleting_self {
            let parent = dir.parent().ok_or("Could not locate the install directory.")?;
            finish_after_exit(parent)?;
        } else {
            let _ = std::fs::remove_dir(&dir);
        }
        let status = RegDeleteKeyW(HKEY_CURRENT_USER, KEY);
        if status != 0 && status != 2 {
            message("Batterino was removed, but Windows could not remove its Apps entry.", MB_OK | MB_ICONWARNING);
        }
        Ok(())
    })();
    if let Err(error) = result { message(&error, MB_OK | MB_ICONERROR); return false; }
    true
}

#[test]
fn installed_uninstaller_is_removed_after_its_process_exits() {
    const CHILD: &str = "BATTERINO_TEST_CLEANUP";
    let exe = std::env::current_exe().unwrap();
    if std::env::var_os(CHILD).is_some() {
        finish_after_exit(exe.parent().unwrap().parent().unwrap()).unwrap();
        return;
    }
    let dir = super::new_staging_dir(&std::env::temp_dir(), "batterino-cleanup-test").unwrap();
    let installed = dir.join("Batterino");
    std::fs::create_dir(&installed).unwrap();
    let worker = installed.join("Uninstall.exe");
    std::fs::copy(exe, &worker).unwrap();
    let status = Command::new(&worker)
        .args(["--exact", "uninstall::installed_uninstaller_is_removed_after_its_process_exits"])
        .env(CHILD, "1").status().unwrap();
    assert!(status.success());
    for _ in 0..100 {
        if !installed.exists() { break; }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!installed.exists(), "Cleanup did not remove the test installation after exit");
    std::fs::remove_dir(dir).unwrap();
}
