use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
    thread::{self, Thread},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const FRAME: u32 = WM_APP + 42;
static HZ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(60);

/// Read the Windows display mode on startup, monitor changes, and display changes.
/// The HID polling interval is entirely independent of this clock.
pub unsafe fn refresh_display(h: HWND) {
    use windows_sys::Win32::Graphics::Gdi::*;
    let monitor = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
    let mut info: MONITORINFOEXW = std::mem::zeroed();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(monitor, &mut info.monitorInfo) == 0 {
        return;
    }
    let mut mode: DEVMODEW = std::mem::zeroed();
    mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
    if EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) != 0
        && mode.dmDisplayFrequency > 1
    {
        HZ.store(mode.dmDisplayFrequency, Ordering::Relaxed);
    }
}
static WORKER: OnceLock<Thread> = OnceLock::new();
static PENDING: AtomicBool = AtomicBool::new(false);

#[link(name = "kernel32")]
extern "system" {
    fn CreateWaitableTimerExW(
        attributes: *const c_void,
        name: *const u16,
        flags: u32,
        access: u32,
    ) -> *mut c_void;
    fn SetWaitableTimer(
        timer: *mut c_void,
        due: *const i64,
        period: i32,
        callback: *const c_void,
        arg: *mut c_void,
        resume: i32,
    ) -> i32;
    fn WaitForSingleObject(handle: *mut c_void, timeout: u32) -> u32;
    fn CloseHandle(handle: *mut c_void) -> i32;
}

/// One outstanding request covers both the timer and the queued window message.
pub fn wake() {
    if let Some(worker) = WORKER.get() {
        if !PENDING.swap(true, Ordering::AcqRel) {
            worker.unpark();
        }
    }
}

pub fn consumed() {
    PENDING.store(false, Ordering::Release);
}

pub fn start(hwnd: usize) {
    WORKER.get_or_init(|| {
        let handle = thread::Builder::new()
            .name("frame clock".into())
            .spawn(move || unsafe {
                let h = hwnd as HWND;
                // High-resolution timer with a fallback for older Windows versions.
                let mut timer = CreateWaitableTimerExW(null(), null(), 2, 0x00100002);
                if timer.is_null() {
                    timer = CreateWaitableTimerExW(null(), null(), 0, 0x00100002);
                }
                let mut deadline = Instant::now();
                loop {
                    thread::park();
                    if !PENDING.load(Ordering::Acquire) {
                        continue;
                    }
                    let period = Duration::from_secs_f64(1.0 / HZ.load(Ordering::Relaxed) as f64);
                    let now = Instant::now();
                    if now > deadline + period {
                        deadline = now;
                    }
                    if let Some(delay) = deadline.checked_duration_since(now) {
                        if !delay.is_zero() {
                            // Relative due times are negative, in 100 ns units.
                            let due = -((delay.as_nanos() + 99) as i64 / 100);
                            if timer.is_null()
                                || SetWaitableTimer(timer, &due, 0, null(), null_mut(), 0) == 0
                                || WaitForSingleObject(timer, u32::MAX) != 0
                            {
                                thread::sleep(delay);
                            }
                        }
                    }
                    deadline += period;
                    if PostMessageW(h, FRAME, 0, 0) == 0 {
                        consumed();
                        break;
                    }
                }
                if !timer.is_null() {
                    CloseHandle(timer);
                }
            })
            .expect("Unable to start frame clock");
        handle.thread().clone()
    });
}
