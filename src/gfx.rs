//! Smooth shapes and icons. Windows' classic drawing has jagged edges, so shapes are computed per
//! pixel into an off-screen picture; text still uses Windows' own renderer.
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;

pub struct Canvas {
    pub dc: HDC,
    target: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    r: RECT,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icon { Play, Loop, Shuffle, Plus, Gear, Down }

impl Canvas {
    /// An off-screen picture of `r`, in the same coordinates as `target`.
    pub fn new(target: HDC, r: RECT) -> Option<Canvas> {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w <= 0 || h <= 0 || w > 16_384 || h > 16_384 {
            return None;
        }
        // SAFETY: creates a w*h 32-bit picture whose memory lives until Drop deletes it.
        unsafe {
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w;
            bi.bmiHeader.biHeight = -h;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            let mut bits = null_mut();
            let bmp = CreateDIBSection(target, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                return None;
            }
            let dc = CreateCompatibleDC(target);
            let old = SelectObject(dc, bmp as HGDIOBJ);
            SetViewportOrgEx(dc, -r.left, -r.top, null_mut());
            Some(Canvas { dc, target, bmp, old, bits: bits as *mut u32, r })
        }
    }

    /// Copies the finished picture to the screen.
    pub fn show(&self) {
        let r = self.r;
        // SAFETY: both DCs are valid for our lifetime.
        unsafe { BitBlt(self.target, r.left, r.top, r.right - r.left, r.bottom - r.top, self.dc, r.left, r.top, SRCCOPY) };
    }

    /// Fills wherever `dist` is negative, with one pixel of smoothing at the edge.
    fn shape(&mut self, b: [f32; 4], c: u32, dist: impl Fn(f32, f32) -> f32) {
        let r = self.r;
        let (w, h) = ((r.right - r.left) as usize, (r.bottom - r.top) as usize);
        // SAFETY: `bits` points at w*h pixels owned by us; GdiFlush makes earlier text land first.
        let px = unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, w * h)
        };
        let x0 = (b[0].floor() as i32 - 1).max(r.left);
        let x1 = (b[2].ceil() as i32 + 1).min(r.right);
        for y in (b[1].floor() as i32 - 1).max(r.top)..(b[3].ceil() as i32 + 1).min(r.bottom) {
            let line = (y - r.top) as usize * w;
            for x in x0..x1 {
                let a = (0.5 - dist(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0);
                if a <= 0.0 {
                    continue;
                }
                let p = &mut px[line + (x - r.left) as usize];
                let a = (a * 256.0) as u32;
                let mix = |s: u32| ((c >> s & 255) * a + (*p >> s & 255) * (256 - a)) >> 8 << s;
                *p = mix(16) | mix(8) | mix(0);
            }
        }
    }

    pub fn fill(&mut self, r: RECT, c: u32) {
        self.round(r, 0.0, c);
    }
    pub fn round(&mut self, r: RECT, rad: f32, c: u32) {
        let b = [r.left as f32, r.top as f32, r.right as f32, r.bottom as f32];
        self.rounded(b, rad, c);
    }
    fn rounded(&mut self, b: [f32; 4], rad: f32, c: u32) {
        let (hw, hh) = ((b[2] - b[0]) / 2.0, (b[3] - b[1]) / 2.0);
        let (cx, cy) = (b[0] + hw, b[1] + hh);
        let rad = rad.min(hw).min(hh).max(0.0);
        self.shape(b, c, |x, y| {
            let (dx, dy) = ((x - cx).abs() - hw + rad, (y - cy).abs() - hh + rad);
            dx.max(dy).min(0.0) + dx.max(0.0).hypot(dy.max(0.0)) - rad
        });
    }
    /// A filled rounded box with a border `line` pixels wide.
    pub fn boxed(&mut self, r: RECT, rad: f32, inside: u32, edge: u32, line: f32) {
        self.round(r, rad, edge);
        let b = [r.left as f32 + line, r.top as f32 + line, r.right as f32 - line, r.bottom as f32 - line];
        self.rounded(b, rad - line, inside);
    }
    pub fn dot(&mut self, x: f32, y: f32, rad: f32, c: u32) {
        self.shape([x - rad, y - rad, x + rad, y + rad], c, |a, b| (a - x).hypot(b - y) - rad);
    }
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), w: f32, c: u32) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).max(0.001);
        self.shape([a.0.min(b.0) - w, a.1.min(b.1) - w, a.0.max(b.0) + w, a.1.max(b.1) + w], c, |x, y| {
            let t = (((x - a.0) * dx + (y - a.1) * dy) / len).clamp(0.0, 1.0);
            (x - a.0 - t * dx).hypot(y - a.1 - t * dy) - w / 2.0
        });
    }
    fn triangle(&mut self, p: [(f32, f32); 3], c: u32) {
        let xs = p.map(|q| q.0);
        let ys = p.map(|q| q.1);
        let min = |v: [f32; 3]| v[0].min(v[1]).min(v[2]);
        let max = |v: [f32; 3]| v[0].max(v[1]).max(v[2]);
        self.shape([min(xs), min(ys), max(xs), max(ys)], c, |x, y| {
            let mut d = f32::MIN;
            for i in 0..3 {
                let (a, b) = (p[i], p[(i + 1) % 3]);
                let (ex, ey) = (b.0 - a.0, b.1 - a.1);
                d = d.max(((x - a.0) * ey - (y - a.1) * ex) / ex.hypot(ey).max(0.001));
            }
            d
        });
    }

    /// Draws an icon centred on (x, y); `s` is one layout unit in pixels.
    pub fn icon(&mut self, i: Icon, x: f32, y: f32, s: f32, c: u32) {
        let w = 1.6 * s;
        let mut l = |a: f32, b: f32, d: f32, e: f32| self.line((x + a * s, y + b * s), (x + d * s, y + e * s), w, c);
        match i {
            Icon::Plus => { l(-5.0, 0.0, 5.0, 0.0); l(0.0, -5.0, 0.0, 5.0); }
            Icon::Down => { l(-4.0, -2.0, 0.0, 2.0); l(0.0, 2.0, 4.0, -2.0); }
            Icon::Shuffle => {
                l(-7.0, -4.0, -3.0, -4.0); l(-3.0, -4.0, 3.0, 4.0); l(3.0, 4.0, 7.0, 4.0);
                l(-7.0, 4.0, -3.0, 4.0); l(-3.0, 4.0, 3.0, -4.0); l(3.0, -4.0, 7.0, -4.0);
                l(5.0, -6.0, 7.0, -4.0); l(5.0, -2.0, 7.0, -4.0); l(5.0, 2.0, 7.0, 4.0); l(5.0, 6.0, 7.0, 4.0);
            }
            Icon::Loop => {
                // Two rounded arrows chasing each other.
                l(-3.0, -4.0, 6.0, -4.0); l(4.0, -6.5, 6.5, -4.0); l(4.0, -1.5, 6.5, -4.0);
                l(-6.0, -1.0, -5.0, -3.2); l(-5.0, -3.2, -3.0, -4.0);
                l(3.0, 4.0, -6.0, 4.0); l(-4.0, 6.5, -6.5, 4.0); l(-4.0, 1.5, -6.5, 4.0);
                l(6.0, 1.0, 5.0, 3.2); l(5.0, 3.2, 3.0, 4.0);
            }
            Icon::Gear => {
                for k in 0..8 {
                    let a = k as f32 * std::f32::consts::FRAC_PI_4;
                    l(a.cos() * 5.0, a.sin() * 5.0, a.cos() * 6.6, a.sin() * 6.6);
                }
                self.shape([x - 8.0 * s, y - 8.0 * s, x + 8.0 * s, y + 8.0 * s], c, |a, b| {
                    ((a - x).hypot(b - y) - 3.8 * s).abs() - 1.3 * s
                });
            }
            Icon::Play => self.triangle([(x - 3.5 * s, y + 5.0 * s), (x - 3.5 * s, y - 5.0 * s), (x + 5.0 * s, y)], c),
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: releases exactly what `new` created.
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteDC(self.dc);
            DeleteObject(self.bmp as HGDIOBJ);
        }
    }
}
