fn main() {
    if std::env::var_os("CARGO_FEATURE_INSTALLER").is_some() {
        println!("cargo:rerun-if-changed=Batterino.exe");
        let app = std::fs::read("Batterino.exe").expect("Build Batterino first");
        let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        std::fs::write(path.join("app.lzms"), compress(&app)).unwrap();
        println!("cargo:rustc-env=APP_LENGTH={}", app.len());
    }
    let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let file = output.join("icon.o");
    let rc = output.join("batterino.rc");
    let version = env!("CARGO_PKG_VERSION");
    let major = env!("CARGO_PKG_VERSION_MAJOR");
    let minor = env!("CARGO_PKG_VERSION_MINOR");
    let patch = env!("CARGO_PKG_VERSION_PATCH");
    let icon_resource = std::fs::read_to_string("battery.rc").expect("Read icon resource");
    std::fs::write(&rc, format!(r#"{icon_resource}

1 VERSIONINFO
 FILEVERSION {major},{minor},{patch},0
 PRODUCTVERSION {major},{minor},{patch},0
 FILEOS 0x40004
 FILETYPE 0x1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "ProductName", "Batterino"
            VALUE "FileVersion", "{version}"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#)).expect("Write Windows version resource");
    assert!(
        std::process::Command::new(std::env::var("WINDRES").unwrap_or("windres".into()))
            .arg("-i")
            .arg(&rc)
            .args(["-O", "coff", "-o"])
            .arg(&file)
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-arg={}", file.display());
    println!("cargo:rerun-if-changed=battery.ico");
    println!("cargo:rerun-if-changed=battery.rc");
}

fn compress(app: &[u8]) -> Vec<u8> {
    use windows_sys::Win32::Storage::Compression::*;
    unsafe {
        let mut handle = std::ptr::null_mut();
        assert_ne!(CreateCompressor(COMPRESS_ALGORITHM_LZMS, std::ptr::null(), &mut handle), 0);
        let mut length = 0;
        Compress(handle, app.as_ptr().cast(), app.len(), std::ptr::null_mut(), 0, &mut length);
        let mut data = vec![0u8; length];
        let ok = Compress(handle, app.as_ptr().cast(), app.len(), data.as_mut_ptr().cast(), data.len(), &mut length);
        CloseCompressor(handle);
        assert_ne!(ok, 0, "Failed to compress the installer payload");
        data.truncate(length);
        data
    }
}
