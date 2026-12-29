use std::{cell::RefCell, ptr::null_mut};
use windows_sys::Win32::{Foundation::HWND, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

#[derive(Default)]
struct Layer {
    n: i32,
    coverage: Vec<(u8, u8)>,
    owned: HICON,
}

impl Drop for Layer {
    fn drop(&mut self) {
        if !self.owned.is_null() {
            unsafe {
                DestroyIcon(self.owned);
            }
        }
    }
}

impl Layer {
    fn resize(&mut self, n: i32) {
        if self.n == n {
            return;
        }
        self.n = n;
        self.coverage.clear();
        let step = 256.0 / n as f64;
        for i in 0..n * n {
            let mut fg = 0;
            let mut bg = 0;
            for k in 0..64 {
                let x = ((i % n) as f64 + (k % 8) as f64 * 0.125 + 0.0625) * step;
                let y = ((i / n) as f64 + (k / 8) as f64 * 0.125 + 0.0625) * step;
                match crate::brand_mark::sample(x, y) {
                    Some(true) => fg += 1,
                    Some(false) => bg += 1,
                    None => {}
                }
            }
            self.coverage.push((fg, bg));
        }
    }

    unsafe fn make(&self, color: u32, background: u32) -> HICON {
        let n = self.n;
        let mut info = BITMAPINFO::default();
        let head = &mut info.bmiHeader;
        head.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        head.biWidth = n;
        head.biHeight = -n;
        head.biPlanes = 1;
        head.biBitCount = 32;
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            return null_mut();
        }
        if bits.is_null() {
            DeleteObject(bitmap);
            return null_mut();
        }
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), self.coverage.len());
        // Premultiplied BGRA, including fractional coverage along the tile edges.
        for (p, &(fg, bg)) in pixels.iter_mut().zip(&self.coverage) {
            let (f, b) = (fg as u32, bg as u32);
            let channel = |shift: u32| {
                (((color >> shift) & 255) * f + ((background >> shift) & 255) * b + 32) >> 6
            };
            *p = (((255 * (f + b) + 32) >> 6) << 24)
                | (channel(0) << 16)
                | (channel(8) << 8)
                | channel(16);
        }
        // The AND mask is word-aligned, at most 128 by 128 monochrome pixels.
        let zeros = [0u8; 2048];
        let mask = CreateBitmap(n, n, 1, 1, zeros.as_ptr().cast());
        if mask.is_null() {
            DeleteObject(bitmap);
            return null_mut();
        }
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: 1,
            hbmColor: bitmap,
            hbmMask: mask,
            ..Default::default()
        });
        DeleteObject(mask);
        DeleteObject(bitmap);
        icon
    }
}

#[derive(Default)]
struct Cache {
    last: Option<(HWND, u32, u32, [i32; 2])>,
    layers: [Layer; 2],
    busy: bool,
}
thread_local! { static CACHE: RefCell<Cache> = RefCell::new(Cache::default()); }

pub unsafe fn tray_icon(color: u32, background: u32) -> HICON {
    thread_local! { static TRAY_LAYER: RefCell<Layer> = RefCell::new(Layer::default()); }
    TRAY_LAYER.with(|layer| {
        let mut layer = layer.borrow_mut();
        layer.resize(GetSystemMetrics(SM_CXSMICON).clamp(16, 128));
        layer.make(color, background)
    })
}

// Explorer can request ICON_SMALL2, which otherwise falls back to the
// executable's embedded icon on some shell paths.
pub fn window_icon(h: HWND, kind: u32) -> Option<isize> {
    CACHE.with(|cache| {
        let state = cache.try_borrow().ok()?;
        if state.last.is_some_and(|(window, ..)| window == h) {
            let icon = state.layers[usize::from(kind == ICON_BIG)].owned;
            (!icon.is_null()).then_some(icon as isize)
        } else {
            None
        }
    })
}

unsafe fn publish(h: HWND, icons: [HICON; 2]) {
    // Keep the class fallback in sync for Explorer and Alt+Tab.
    for (class_slot, icon) in [GCLP_HICONSM, GCLP_HICON].into_iter().zip(icons) {
        if GetClassLongPtrW(h, class_slot) != icon as usize {
            SetClassLongPtrW(h, class_slot, icon as isize);
        }
    }
    for (kind, icon) in [ICON_SMALL, ICON_BIG].into_iter().zip(icons) {
        SendMessageW(h, WM_SETICON, kind as usize, icon as isize);
    }
}

pub unsafe fn update(h: HWND, color: u32, background: u32) {
    update_icons(h, color, background, false);
}

pub unsafe fn refresh(h: HWND, color: u32, background: u32) {
    update_icons(h, color, background, true);
}

unsafe fn update_icons(h: HWND, color: u32, background: u32, force: bool) {
    if h.is_null() {
        return;
    }
    let sizes = [
        GetSystemMetrics(SM_CXSMICON).clamp(16, 128),
        GetSystemMetrics(SM_CXICON).clamp(48, 128),
    ];
    let key = (h, color, background, sizes);
    CACHE.with(|cache| {
        let mut state = cache.borrow_mut();
        if state.busy {
            return;
        }
        if state.last == Some(key) {
            let icons = [state.layers[0].owned, state.layers[1].owned];
            state.busy = true;
            drop(state);
            if force || [ICON_SMALL, ICON_BIG].into_iter().zip(icons).any(|(kind, icon)| {
                SendMessageW(h, WM_GETICON, kind as usize, 0) as HICON != icon
            }) {
                publish(h, icons);
            }
            cache.borrow_mut().busy = false;
            return;
        }
        let mut fresh = [null_mut(); 2];
        for i in 0..2 {
            state.layers[i].resize(sizes[i]);
            fresh[i] = state.layers[i].make(color, background);
            if fresh[i].is_null() {
                for &icon in &fresh[..i] {
                    DestroyIcon(icon);
                }
                return;
            }
        }
        // Make both handles available before WM_SETICON can re-enter WM_GETICON.
        let previous = std::array::from_fn::<_, 2, _>(|i| {
            std::mem::replace(&mut state.layers[i].owned, fresh[i])
        });
        state.last = Some(key);
        state.busy = true;
        drop(state);
        publish(h, fresh);
        for old in previous {
            if !old.is_null() {
                DestroyIcon(old);
            }
        }
        cache.borrow_mut().busy = false;
    });
}

#[test]
fn window_icons_follow_palette_and_recover_missing_handles() {
    unsafe {
        let class = windows_sys::w!("BatterinoIconTest");
        let instance = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
        assert_ne!(RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        }), 0);
        let h = CreateWindowExW(
            0, class, windows_sys::w!("Batterino icon test"),
            WS_OVERLAPPEDWINDOW, 0, 0, 100, 100, null_mut(), null_mut(),
            instance,
            std::ptr::null(),
        );
        assert!(!h.is_null());
        let handles = || [ICON_SMALL, ICON_BIG].map(|kind| SendMessageW(h, WM_GETICON, kind as usize, 0));
        update(h, 0x00ff00, 0x181818);
        let green = handles();
        update(h, 0xff3399, 0x181818);
        let purple = handles();
        update(h, 0xff3399, 0xe9eff5);
        let light = handles();
        assert_ne!(light, purple);
        update(h, 0xff3399, 0x181818);
        let purple = handles();
        assert_eq!(window_icon(h, ICON_SMALL2), Some(purple[0]));
        assert_eq!(GetClassLongPtrW(h, GCLP_HICONSM), purple[0] as usize);
        assert_eq!(GetClassLongPtrW(h, GCLP_HICON), purple[1] as usize);
        for kind in [ICON_SMALL, ICON_BIG] {
            SendMessageW(h, WM_SETICON, kind as usize, 0);
        }
        refresh(h, 0xff3399, 0x181818);
        let restored = handles();
        DestroyWindow(h);
        UnregisterClassW(class, instance);
        for (old, new) in green.into_iter().zip(purple) {
            assert_ne!(old, 0);
            assert_ne!(new, 0);
            assert_ne!(old, new);
        }
        assert_eq!(restored, purple);
    }
}
