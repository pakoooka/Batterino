use std::{cell::RefCell, ptr::null_mut};
use windows_sys::Win32::Graphics::Gdi::*;
mod gpu;
struct Buffer {
    dc: HDC,
    bm: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    info: BITMAPINFO,
    out: Vec<u32>,
    renderer: Option<gpu::Renderer>,
    failed: bool,
    w: i32,
    h: i32,
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bm);
            DeleteDC(self.dc);
        }
    }
}
impl Buffer {
    unsafe fn new(dest: HDC, w: i32, h: i32, scale: i32) -> Option<Self> {
        let mut info = BITMAPINFO::default();
        let head = &mut info.bmiHeader;
        head.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        head.biWidth = w * scale;
        head.biHeight = -h * scale;
        head.biPlanes = 1;
        head.biBitCount = 32;
        let mut ptr = null_mut();
        let bm = CreateDIBSection(dest, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
        if bm.is_null() {
            return None;
        }
        let dc = CreateCompatibleDC(dest);
        if dc.is_null() {
            DeleteObject(bm);
            return None;
        }
        let old = SelectObject(dc, bm);
        SelectObject(dc, GetStockObject(NULL_PEN));
        SetBkMode(dc, TRANSPARENT as _);
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        Some(Self {
            dc,
            bm,
            old,
            bits: ptr.cast(),
            info,
            out: Vec::new(),
            renderer: None,
            failed: false,
            w,
            h,
        })
    }
    unsafe fn present(&mut self, dest: HDC, accelerated: bool) {
        GdiFlush();
        if accelerated && !self.failed {
            if self.renderer.is_none() {
                self.renderer = gpu::Renderer::new(WindowFromDC(dest), self.w as u32, self.h as u32);
                self.out = Vec::new();
            }
            if self.renderer.as_ref().is_some_and(|gpu| gpu.draw(self.bits)) {
                return;
            }
            self.failed = true;
        }
        self.renderer = None;
        if !accelerated { self.failed = false; }
        let w = self.w as usize;
        self.out.resize(w * self.h as usize, 0);
        let data = std::slice::from_raw_parts(self.bits, self.out.len() * 4);
        for (source, out) in data.chunks_exact(4 * w).zip(self.out.chunks_exact_mut(w)) {
            let (a, b) = source.split_at(2 * w);
            let mut x = 0;
            #[cfg(target_arch = "x86_64")]
            {
                use std::arch::x86_64::*;
                while x + 4 <= w {
                    let pair = |j: usize| {
                        let v = _mm_avg_epu8(
                            _mm_loadu_si128(a.as_ptr().add(j).cast()),
                            _mm_loadu_si128(b.as_ptr().add(j).cast()),
                        );
                        _mm_shuffle_epi32::<0xd8>(_mm_avg_epu8(v, _mm_srli_si128::<4>(v)))
                    };
                    let pixels = _mm_unpacklo_epi64(pair(x * 2), pair(x * 2 + 4));
                    _mm_storeu_si128(out.as_mut_ptr().add(x).cast(), pixels);
                    x += 4;
                }
            }
            let avg = |a: u32, b: u32| (a & b) + (((a ^ b) & 0xfefefefe) >> 1);
            for j in x..w {
                let i = j * 2;
                out[j] = avg(avg(a[i], b[i]), avg(a[i + 1], b[i + 1]));
            }
        }
        SetDIBitsToDevice(
            dest,
            0,
            0,
            self.w as _,
            self.h as _,
            0,
            0,
            0,
            self.h as _,
            self.out.as_ptr().cast(),
            &self.info,
            DIB_RGB_COLORS,
        );
    }
}
thread_local! {static SURFACE:RefCell<Option<Buffer>>=const{RefCell::new(None)};}
thread_local! {static RESIZE_SURFACE:RefCell<Option<Buffer>>=const{RefCell::new(None)};}

/// Reuse a native-resolution back buffer while Windows is moving the edges.
pub unsafe fn paint_resize(dest: HDC, w: i32, h: i32, ww: i32, hh: i32, draw: impl FnOnce(HDC)) {
    RESIZE_SURFACE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.as_ref().is_none_or(|b| b.w < w || b.h < h) {
            let capacity = |size| (size + 127) & !127;
            let width = slot.as_ref().map_or(capacity(w), |b| b.w.max(capacity(w)));
            let height = slot.as_ref().map_or(capacity(h), |b| b.h.max(capacity(h)));
            *slot = Buffer::new(dest, width, height, 1);
        }
        if let Some(b) = slot.as_ref() {
            let d = b.dc;
            let state = SaveDC(d);
            SetMapMode(d, MM_ANISOTROPIC);
            SetWindowExtEx(d, ww, hh, null_mut());
            SetViewportExtEx(d, w, h, null_mut());
            draw(d);
            RestoreDC(d, state);
            BitBlt(dest, 0, 0, w, h, d, 0, 0, SRCCOPY);
        }
    });
}

pub fn finish_resize() {
    RESIZE_SURFACE.with(|slot| *slot.borrow_mut() = None);
}

#[test]
fn live_resize_reuses_buffer_and_paints_new_area() {
    unsafe {
        let dest = Buffer::new(null_mut(), 256, 256, 1).unwrap();
        let color = 0x0000e800;
        let brush = CreateSolidBrush(color);
        let mut original: HBITMAP = null_mut();
        for size in [80, 120, 97] {
            paint_resize(dest.dc, size, size, size, size, |dc| {
                let area = windows_sys::Win32::Foundation::RECT {
                    left: 0, top: 0, right: size, bottom: size,
                };
                FillRect(dc, &area, brush);
            });
            let bitmap = RESIZE_SURFACE.with(|slot| slot.borrow().as_ref().unwrap().bm);
            if original.is_null() { original = bitmap; }
            assert_eq!(bitmap, original);
            assert_eq!(GetPixel(dest.dc, size - 1, size - 1), color);
        }
        DeleteObject(brush);
        finish_resize();
        assert!(RESIZE_SURFACE.with(|slot| slot.borrow().is_none()));
    }
}

pub unsafe fn paint(dest: HDC, w: i32, h: i32, ww: i32, hh: i32, gpu: bool, draw: impl FnOnce(HDC)) {
    SURFACE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.as_ref().is_none_or(|b| b.w != w || b.h != h) {
            *slot = None;
            *slot = Buffer::new(dest, w, h, 2);
        }
        if let Some(b) = slot.as_mut() {
            let d = b.dc;
            let state = SaveDC(d);
            SetMapMode(d, MM_ANISOTROPIC);
            SetWindowExtEx(d, ww, hh, null_mut());
            SetViewportExtEx(d, w * 2, h * 2, null_mut());
            draw(d);
            RestoreDC(d, state);
            b.present(dest, gpu);
        }
    });
}
pub fn release() {
    SURFACE.with(|slot| *slot.borrow_mut() = None);
}
