use std::{
    ptr::{null, null_mut},
    sync::OnceLock,
    thread,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::Gdi::{
            GetDC, GetDeviceCaps, MonitorFromRect, ReleaseDC, ScreenToClient, LOGPIXELSX,
            MONITOR_DEFAULTTONULL,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
};

#[link(name = "user32")]
extern "system" {
    fn SetProcessDPIAware() -> i32;
}
#[link(name = "dwmapi", kind = "raw-dylib")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: HWND, attribute: u32, value: *const u32, size: u32) -> i32;
}
pub unsafe fn scale() -> f64 {
    static SCALE: OnceLock<f64> = OnceLock::new();
    *SCALE.get_or_init(|| {
        let dc = GetDC(null_mut());
        if dc.is_null() {
            return 1.0;
        }
        let dpi = GetDeviceCaps(dc, LOGPIXELSX as i32);
        ReleaseDC(null_mut(), dc);
        if dpi > 0 {
            dpi as f64 / 96.0
        } else {
            1.0
        }
    })
}

pub unsafe fn minimum(l: isize) {
    if let Some(info) = (l as *mut MINMAXINFO).as_mut() {
        info.ptMinTrackSize.x = (420.0 * scale()).round() as i32;
        info.ptMinTrackSize.y = (480.0 * scale()).round() as i32;
    }
}

pub unsafe fn title(h: HWND, dark: bool, color: u32) {
    // Older versions of Windows ignore unsupported frame attributes.
    DwmSetWindowAttribute(h, 20, &(dark as u32), 4);
    DwmSetWindowAttribute(h, 35, &color, 4);
}

fn path() -> Option<std::path::PathBuf> {
    let dir = std::env::var_os("LOCALAPPDATA").filter(|s| !s.is_empty())?;
    Some(
        std::path::PathBuf::from(dir)
            .join("Batterino")
            .join("window.ini"),
    )
}

unsafe fn placement(h: HWND) -> Option<WINDOWPLACEMENT> {
    let mut p = WINDOWPLACEMENT {
        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    (GetWindowPlacement(h, &mut p) != 0).then_some(p)
}

unsafe fn save(h: HWND) {
    let (Some(p), Some(path)) = (placement(h), path()) else {
        return;
    };
    let r = p.rcNormalPosition;
    let maximized = p.showCmd == SW_SHOWMAXIMIZED as u32
        || (IsIconic(h) != 0 && p.flags & WPF_RESTORETOMAXIMIZED != 0);
    let data = format!(
        "{} {} {} {} {}\n",
        r.left, r.top, r.right, r.bottom, maximized as u8
    );
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(path, data);
    }
}

unsafe fn restore(h: HWND) -> Option<()> {
    let data = std::fs::read_to_string(path()?).ok()?;
    let mut parts = data.split_whitespace();
    let mut num = || parts.next()?.parse::<i32>().ok();
    let r = RECT {
        left: num()?,
        top: num()?,
        right: num()?,
        bottom: num()?,
    };
    let maximized = num()? == 1;
    let width = r.right.checked_sub(r.left)?;
    let height = r.bottom.checked_sub(r.top)?;
    if !(200..=65535).contains(&width) || !(200..=65535).contains(&height) {
        return None;
    }
    // Require a reachable part of the drag area after monitor changes.
    let drag = RECT {
        left: r.left + 30,
        right: (r.right - (225. * scale()) as i32).max(r.left + 60),
        top: r.top + 10,
        bottom: r.top + 32,
    };
    if MonitorFromRect(&drag, MONITOR_DEFAULTTONULL).is_null() {
        return None;
    }
    let mut p = placement(h)?;
    p.rcNormalPosition = r;
    p.flags = 0;
    p.showCmd = if maximized {
        SW_SHOWMAXIMIZED
    } else {
        SW_SHOWNORMAL
    } as u32;
    (SetWindowPlacement(h, &p) != 0).then_some(())
}

pub unsafe fn chrome(h: HWND, m: u32, w: usize, l: isize) -> Option<isize> {
    match m {
        WM_NCCALCSIZE if l != 0 => {
            // Both forms of this message start with the proposed outer RECT.
            let r = l as *mut RECT;
            let top = (*r).top;
            DefWindowProcW(h, m, w, l);
            // Keep the side and bottom resize frame. When maximized, Windows
            // also positions the top resize border outside the work area.
            (*r).top = top
                + if IsZoomed(h) != 0 {
                    GetSystemMetrics(SM_CYSIZEFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER)
                } else {
                    0
                };
            Some(0)
        }
        WM_NCHITTEST => {
            let mut pt = windows_sys::Win32::Foundation::POINT {
                x: l as i16 as i32,
                y: (l >> 16) as i16 as i32,
            };
            let mut r = RECT::default();
            if ScreenToClient(h, &mut pt) == 0 || GetClientRect(h, &mut r) == 0 {
                return None;
            }
            let k = scale();
            if IsZoomed(h) == 0 {
                let edge = (5. * k).round() as i32;
                let corner = (12. * k).round() as i32;
                let hit = if pt.y < edge {
                    if pt.x < corner {
                        HTTOPLEFT
                    } else if pt.x >= r.right - corner {
                        HTTOPRIGHT
                    } else {
                        HTTOP
                    }
                } else if pt.y >= r.bottom - edge {
                    if pt.x < corner {
                        HTBOTTOMLEFT
                    } else if pt.x >= r.right - corner {
                        HTBOTTOMRIGHT
                    } else {
                        HTBOTTOM
                    }
                } else if pt.x < edge {
                    HTLEFT
                } else if pt.x >= r.right - edge {
                    HTRIGHT
                } else {
                    HTCLIENT
                };
                if hit != HTCLIENT {
                    return Some(hit as isize);
                }
            }
            // HTCAPTION delegates drag, snap and double-click to Windows.
            // Keep the two custom header controls clickable instead of treating
            // them as the draggable caption area.
            if pt.y < (58. * k).round() as i32 && pt.x < r.right - (140. * k).round() as i32 {
                Some(HTCAPTION as isize)
            } else {
                Some(HTCLIENT as isize)
            }
        }
        WM_DESTROY => {
            save(h);
            None
        }
        _ => None,
    }
}
pub unsafe fn run(proc: WNDPROC, monitor: fn(usize)) {
    SetProcessDPIAware();
    let instance = GetModuleHandleW(null());
    let name = w!("Batterino");
    let class = WNDCLASSW {
        lpfnWndProc: proc,
        hInstance: instance,
        hIcon: LoadIconW(instance, 1usize as _),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: name,
        style: CS_HREDRAW | CS_VREDRAW,
        ..Default::default()
    };
    if RegisterClassW(&class) == 0 {
        return;
    }
    let mut frame = RECT {
        right: (780.0 * scale()).round() as i32,
        bottom: (530.0 * scale()).round() as i32,
        ..Default::default()
    };
    AdjustWindowRect(&mut frame, WS_OVERLAPPEDWINDOW, 0);
    frame.top = 0;
    let mut area = RECT {
        right: GetSystemMetrics(SM_CXSCREEN),
        bottom: GetSystemMetrics(SM_CYSCREEN),
        ..Default::default()
    };
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
    let width = (frame.right - frame.left).min(area.right - area.left);
    let height = (frame.bottom - frame.top).min(area.bottom - area.top);
    let h = CreateWindowExW(
        0,
        name,
        name,
        WS_OVERLAPPEDWINDOW,
        (area.left + area.right - width) / 2,
        (area.top + area.bottom - height) / 2,
        width,
        height,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if h.is_null() {
        return;
    }
    let background = std::env::args_os().any(|a| a == "--background") && super::settings::load().tray;
    if !background && restore(h).is_none() {
        ShowWindow(h, SW_SHOW);
    }
    let id = h as usize;
    thread::spawn(move || monitor(id));
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}
