//! Direct2D hardware presentation of the 2x GDI canvas.
use std::{ffi::c_void, ptr::{null, null_mut}};
use windows_sys::{core::GUID, Win32::Foundation::HWND};

type Raw = *mut c_void;

#[link(name = "d2d1", kind = "raw-dylib")]
extern "system" {
    fn D2D1CreateFactory(kind: u32, iid: *const GUID, options: *const c_void, out: *mut Raw) -> i32;
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Size { width: u32, height: u32 }
#[repr(C)]
struct WindowProperties { hwnd: HWND, size: Size, options: u32 }
#[repr(C)]
struct BitmapProperties { format: u32, alpha: u32, dpi_x: f32, dpi_y: f32 }
#[repr(C)]
struct TargetProperties { kind: u32, bitmap: BitmapProperties, usage: u32, level: u32 }

struct Com(Raw);
impl Com {
    // Direct2D 1.0 COM methods use the fixed Windows SDK interface layout.
    unsafe fn method<T: Copy>(&self, slot: usize) -> T {
        let table = *(self.0 as *const *const Raw);
        std::mem::transmute_copy(&*table.add(slot))
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let release: unsafe extern "system" fn(Raw) -> u32 = self.method(2);
                release(self.0);
            }
        }
    }
}

pub struct Renderer {
    bitmap: Com,
    target: Com,
    size: Size,
}

#[test]
fn hidden_window_presentation() {
    use windows_sys::{w, Win32::UI::WindowsAndMessaging::*};
    unsafe {
        assert!(Renderer::new(null_mut(), 64, 64).is_none());
        let window = CreateWindowExW(0, w!("STATIC"), null(), WS_POPUP, 0, 0, 64, 64,
            null_mut(), null_mut(), null_mut(), null());
        assert!(!window.is_null());
        if let Some(renderer) = Renderer::new(window, 64, 64) {
            assert!(renderer.draw(vec![0xff224466; 128 * 128].as_ptr()));
            println!("Hardware presentation succeeded");
        } else {
            println!("Hardware unavailable, using CPU fallback");
        }
        DestroyWindow(window);
    }
}

impl Renderer {
    pub unsafe fn new(hwnd: HWND, width: u32, height: u32) -> Option<Self> {
        if hwnd.is_null() { return None; }
        let iid = GUID::from_u128(0x06152247_6f50_465a_9245_118bfd3b6007);
        let mut factory = Com(null_mut());
        if D2D1CreateFactory(0, &iid, null(), &mut factory.0) < 0 { return None; }
        let size = Size { width, height };
        let window = WindowProperties { hwnd, size, options: 0 };
        // Hardware only, BGRA8 with ignored alpha and pixel coordinates.
        let props = TargetProperties {
            kind: 2,
            bitmap: BitmapProperties { format: 87, alpha: 3, dpi_x: 96., dpi_y: 96. },
            usage: 0, level: 0,
        };
        let mut target = Com(null_mut());
        let create_target: unsafe extern "system" fn(Raw, *const TargetProperties, *const WindowProperties, *mut Raw) -> i32 = factory.method(14);
        if create_target(factory.0, &props, &window, &mut target.0) < 0 { return None; }
        let mut bitmap = Com(null_mut());
        let create_bitmap: unsafe extern "system" fn(Raw, Size, *const c_void, u32, *const BitmapProperties, *mut Raw) -> i32 = target.method(4);
        let source = Size { width: width * 2, height: height * 2 };
        if create_bitmap(target.0, source, null(), 0, &props.bitmap, &mut bitmap.0) < 0 { return None; }
        Some(Self { bitmap, target, size })
    }

    pub unsafe fn draw(&self, pixels: *const u32) -> bool {
        let upload: unsafe extern "system" fn(Raw, *const u32, *const u32, u32) -> i32 = self.bitmap.method(10);
        if upload(self.bitmap.0, null(), pixels, self.size.width * 8) < 0 { return false; }
        let begin: unsafe extern "system" fn(Raw) = self.target.method(48);
        let draw: unsafe extern "system" fn(Raw, Raw, *const f32, f32, u32, *const f32) = self.target.method(26);
        let end: unsafe extern "system" fn(Raw, *mut u64, *mut u64) -> i32 = self.target.method(49);
        let rect = [0., 0., self.size.width as f32, self.size.height as f32];
        begin(self.target.0);
        draw(self.target.0, self.bitmap.0, rect.as_ptr(), 1., 1, null());
        end(self.target.0, null_mut(), null_mut()) >= 0
    }
}
