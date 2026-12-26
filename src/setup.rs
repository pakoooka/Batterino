#![windows_subsystem = "windows"]
#![allow(dead_code)]
mod settings;
mod startup;
mod uninstall;

use std::{ffi::{c_void, OsString}, os::windows::ffi::{OsStrExt, OsStringExt}, path::{Path, PathBuf}, ptr::null_mut};
use windows_sys::{core::GUID, Win32::{System::Com::*, UI::{Shell::*, WindowsAndMessaging::*}}};

const APP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app.lzms"));

fn unpack_app() -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Storage::Compression::*;
    let mut bytes = vec![0u8; env!("APP_LENGTH").parse::<usize>().unwrap()];
    let mut written = 0;
    unsafe {
        let mut handle = null_mut();
        if CreateDecompressor(COMPRESS_ALGORITHM_LZMS, std::ptr::null(), &mut handle) == 0 {
            return Err("Windows could not start decompression.".into());
        }
        let ok = Decompress(handle, APP.as_ptr().cast(), APP.len(), bytes.as_mut_ptr().cast(), bytes.len(), &mut written);
        CloseDecompressor(handle);
        if ok == 0 || written != bytes.len() || !bytes.starts_with(b"MZ") {
            return Err("Could not extract Batterino. Download the installer again.".into());
        }
    }
    Ok(bytes)
}
const LINK_IID: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
const FILE_IID: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);
const EXIT_APP: u32 = WM_APP + 78;
const CHECKED: u32 = 1;

unsafe fn close_running_app() -> Result<(), &'static str> {
    use windows_sys::{core::w, Win32::{Foundation::CloseHandle, System::Threading::{OpenProcess, WaitForSingleObject}}};
    const SYNCHRONIZE: u32 = 0x0010_0000;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    loop {
        let window = FindWindowW(w!("Batterino"), std::ptr::null());
        if window.is_null() { return Ok(()); }
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() { return Err("Batterino did not exit. Try again after closing it from the tray."); }
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        let process = OpenProcess(SYNCHRONIZE, 0, pid);
        PostMessageW(window, EXIT_APP, 0, 0);
        if process.is_null() {
            std::thread::sleep(std::time::Duration::from_millis(50));
        } else {
            WaitForSingleObject(process, remaining.as_millis() as u32);
            CloseHandle(process);
        }
    }
}

fn wide(path: &Path) -> Vec<u16> { path.as_os_str().encode_wide().chain(Some(0)).collect() }

unsafe fn known_folder(id: &GUID) -> Result<PathBuf, String> {
    let mut p = null_mut();
    let hr = SHGetKnownFolderPath(id, 0, null_mut(), &mut p);
    if hr < 0 || p.is_null() { return Err("Could not locate a Windows folder.".into()); }
    let mut len = 0;
    while *p.add(len) != 0 { len += 1; }
    let path = PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(p, len)));
    CoTaskMemFree(p.cast());
    Ok(path)
}

// The shell link and persistence interfaces expose standard COM vtables.
unsafe fn method<T: Copy>(object: *mut c_void, slot: usize) -> T {
    let table = *(object as *mut *mut *mut c_void);
    std::mem::transmute_copy(&*table.add(slot))
}
struct Com(*mut c_void);
impl Drop for Com {
    fn drop(&mut self) {
        if !self.0.is_null() { unsafe { let release: unsafe extern "system" fn(*mut c_void) -> u32 = method(self.0, 2); release(self.0); } }
    }
}

unsafe fn shortcut(destination: &Path, exe: &Path) -> Result<(), String> {
    let mut raw = null_mut();
    if CoCreateInstance(&ShellLink, null_mut(), CLSCTX_INPROC_SERVER, &LINK_IID, &mut raw) < 0 {
        return Err("Could not create a Windows shortcut.".into());
    }
    let link = Com(raw);
    let set_path: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 = method(link.0, 20);
    let set_dir: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 = method(link.0, 9);
    if set_path(link.0, wide(exe).as_ptr()) < 0 { return Err("Could not set the shortcut target.".into()); }
    if let Some(dir) = exe.parent() { set_dir(link.0, wide(dir).as_ptr()); }
    let query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32 = method(link.0, 0);
    let mut file = null_mut();
    if query(link.0, &FILE_IID, &mut file) < 0 { return Err("Could not save the shortcut.".into()); }
    let file = Com(file);
    let save: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32 = method(file.0, 6);
    if save(file.0, wide(destination).as_ptr(), 1) < 0 { return Err("Could not save the shortcut.".into()); }
    Ok(())
}

fn install_dir() -> Result<PathBuf, String> {
    let root = std::env::var_os("LOCALAPPDATA").ok_or("Local AppData was not found.")?;
    Ok(PathBuf::from(root).join("Programs").join("Batterino"))
}

const INSTALLED_FILES: [&str; 2] = ["Batterino.exe", "Uninstall.exe"];

fn new_staging_dir(parent: &Path, prefix: &str) -> std::io::Result<PathBuf> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map_err(std::io::Error::other)?.as_nanos();
    let dir = parent.join(format!("{prefix}-{}-{stamp}", std::process::id()));
    std::fs::create_dir(&dir)?;
    Ok(dir)
}

fn commit_install(
    dir: &Path,
    stage: &Path,
    register: impl FnOnce() -> Result<(), String>,
) -> Result<Vec<String>, String> {
    let mut backed_up = [false; 2];
    let mut installed = [false; 2];
    let result = (|| {
        for (i, name) in INSTALLED_FILES.iter().enumerate() {
            let path = dir.join(name);
            let backup = stage.join(format!("{name}.previous"));
            match std::fs::rename(&path, &backup) {
                Ok(()) => backed_up[i] = true,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound && !path.exists() => {}
                Err(err) => return Err(format!("Could not back up {name}. {err}")),
            }
            std::fs::rename(stage.join(name), &path)
                .map_err(|err| format!("Could not install {name}. {err}"))?;
            installed[i] = true;
        }
        register()
    })();
    let mut warnings = Vec::new();
    if let Err(error) = result {
        let mut rollback_error = None;
        for (i, name) in INSTALLED_FILES.iter().enumerate().rev() {
            let path = dir.join(name);
            let restored = if backed_up[i] {
                std::fs::rename(stage.join(format!("{name}.previous")), path)
            } else if installed[i] {
                std::fs::remove_file(path)
            } else { Ok(()) };
            if let Err(err) = restored { rollback_error = Some(err); }
        }
        if let Some(err) = rollback_error {
            return Err(format!("{error}\nCould not fully restore the previous installation. Backups are in {}. {err}", stage.display()));
        }
        for name in INSTALLED_FILES { let _ = std::fs::remove_file(stage.join(name)); }
        let _ = std::fs::remove_dir(stage);
        return Err(format!("Installation did not complete. Changes to program files were rolled back.\n{error}"));
    }
    for (i, name) in INSTALLED_FILES.iter().enumerate() {
        if backed_up[i] { let _ = std::fs::remove_file(stage.join(format!("{name}.previous"))); }
    }
    if std::fs::remove_dir(stage).is_err() {
        warnings.push(format!("Setup could not remove its staging folder. {}", stage.display()));
    }
    Ok(warnings)
}

unsafe fn install(desktop: bool, programs: bool, start_at_login: bool) -> Result<Vec<String>, String> {
    let dir = install_dir()?;
    let payload = unpack_app()?;
    let setup = std::env::current_exe().map_err(|err| err.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|err| format!("Could not create the install folder. {err}"))?;
    let stage = new_staging_dir(&dir, ".setup").map_err(|err| format!("Could not stage installation. {err}"))?;
    if let Err(err) = std::fs::write(stage.join(INSTALLED_FILES[0]), payload)
        .and_then(|_| std::fs::copy(setup, stage.join(INSTALLED_FILES[1])).map(|_| ()))
    {
        for name in INSTALLED_FILES { let _ = std::fs::remove_file(stage.join(name)); }
        let _ = std::fs::remove_dir(&stage);
        let _ = std::fs::remove_dir(&dir);
        return Err(format!("Could not prepare the app and uninstaller. {err}"));
    }
    let mut warnings = match commit_install(&dir, &stage, || uninstall::register(&dir)) {
        Ok(warnings) => warnings,
        Err(err) => {
            let _ = std::fs::remove_dir(&dir);
            return Err(err);
        }
    };
    for name in INSTALLED_FILES {
        SHChangeNotify(SHCNE_UPDATEITEM as i32, SHCNF_PATHW, wide(&dir.join(name)).as_ptr().cast(), null_mut());
    }
    let exe = dir.join(INSTALLED_FILES[0]);
    for (enabled, folder, label) in [(desktop, FOLDERID_Desktop, "Desktop"), (programs, FOLDERID_Programs, "Start menu")] {
        if enabled {
            let result = known_folder(&folder).and_then(|p| shortcut(&p.join("Batterino.lnk"), &exe));
            if let Err(e) = result { warnings.push(format!("{label} shortcut. {e}")); }
        }
    }
    let mut s = settings::load();
    match startup::set_at(start_at_login, Some(&exe)) {
        Ok(()) => s.startup = start_at_login,
        Err(error) => warnings.push(format!("Could not change Start at login. Windows error {error}.")),
    }
    settings::save(s);
    Ok(warnings)
}

mod surface;
mod setup_ui;
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    unsafe {

        setup_ui::run(args.iter().any(|a| a == "--uninstall"));
    }
}

#[test]
fn embedded_application_matches_release() {
    assert!(unpack_app().unwrap().as_slice() == include_bytes!("../Batterino.exe"));
}

#[test]
fn fresh_settings_require_startup_opt_in() {
    let s = settings::Settings::default();
    assert!(s.close_to_tray && !s.startup && s.tray);
}

#[test]
fn failed_registration_restores_previous_program_files() {
    let dir = new_staging_dir(&std::env::temp_dir(), "batterino-install-test").unwrap();
    for existing in [false, true] {
        let stage = new_staging_dir(&dir, ".setup-test").unwrap();
        for name in INSTALLED_FILES {
            std::fs::write(stage.join(name), b"new").unwrap();
            if existing { std::fs::write(dir.join(name), b"old").unwrap(); }
        }
        let result = commit_install(&dir, &stage, || Err("Registration failed".into()));
        assert!(result.unwrap_err().contains("rolled back"));
        assert!(!stage.exists());
        for name in INSTALLED_FILES {
            let path = dir.join(name);
            if existing {
                assert_eq!(std::fs::read(&path).unwrap(), b"old");
                std::fs::remove_file(path).unwrap();
            } else {
                assert!(!path.exists());
            }
        }
    }
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn windows_shortcut_can_be_saved() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("work")
        .join(format!("shortcut-test-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let link = root.join("Batterino.lnk");
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Batterino.exe");
    unsafe {
        assert!(CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) >= 0);
        let result = shortcut(&link, &exe);
        CoUninitialize();
        let created = link.is_file();
        let _ = std::fs::remove_file(&link);
        let _ = std::fs::remove_dir(&root);
        assert!(result.is_ok() && created);
    }
}
