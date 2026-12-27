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
pub enum Icon { Plus, Minus, Close, Check, Sliders, Left, Right, Pencil }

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
        self.paint_with(b, |x, y| (dist(x, y), c, 255));
    }
    /// `f` gives the distance to the edge, a colour already multiplied by its opacity, and that opacity.
    fn paint_with(&mut self, b: [f32; 4], f: impl Fn(f32, f32) -> (f32, u32, u32)) {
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
                let (d, c, opacity) = f(x as f32 + 0.5, y as f32 + 0.5);
                let a = (0.5 - d).clamp(0.0, 1.0);
                if a <= 0.0 {
                    continue;
                }
                let p = &mut px[line + (x - r.left) as usize];
                let a = (a * 256.0) as u32;
                let mix = |s: u32| (((c >> s & 255) * a + (*p >> s & 255) * (256 - a * opacity / 255)) >> 8).min(255) << s;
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
    /// A square standing on its corner.
    pub fn diamond(&mut self, x: f32, y: f32, rad: f32, c: u32) {
        self.shape([x - rad, y - rad, x + rad, y + rad], c, |a, b| ((a - x).abs() + (b - y).abs() - rad) * 0.7);
    }
    pub fn dot(&mut self, x: f32, y: f32, rad: f32, c: u32) {
        self.shape([x - rad, y - rad, x + rad, y + rad], c, |a, b| (a - x).hypot(b - y) - rad);
    }
    /// A picture stretched over `r` with rounded corners. `dim` darkens it, from 0 (black) to 256.
    pub fn picture(&mut self, r: RECT, rad: f32, p: &crate::img::Pic, dim: u32) {
        let (hw, hh) = ((r.right - r.left) as f32 / 2.0, (r.bottom - r.top) as f32 / 2.0);
        let (cx, cy) = (r.left as f32 + hw, r.top as f32 + hh);
        let rad = rad.min(hw).min(hh).max(0.0);
        // Fills the frame and cuts what sticks out, as Discord does.
        let k = (p.w as f32 / (hw * 2.0)).min(p.h as f32 / (hh * 2.0));
        let (ox, oy) = (p.w as f32 / 2.0, p.h as f32 / 2.0);
        // Averages several points when shrinking, so small thumbnails stay clean.
        let n = (k.ceil() as i32).clamp(1, 6);
        self.paint_with([r.left as f32, r.top as f32, r.right as f32, r.bottom as f32], |x, y| {
            let (dx, dy) = ((x - cx).abs() - hw + rad, (y - cy).abs() - hh + rad);
            let d = dx.max(dy).min(0.0) + dx.max(0.0).hypot(dy.max(0.0)) - rad;
            let mut sum = [0u32; 4];
            for j in 0..n {
                for i in 0..n {
                    let at = |v: i32| (v as f32 + 0.5) / n as f32 - 0.5;
                    let c = p.at((x + at(i) - cx) * k + ox - 0.5, (y + at(j) - cy) * k + oy - 0.5);
                    for k in 0..4 {
                        sum[k] += c[k];
                    }
                }
            }
            let c = sum.map(|v| v / (n * n) as u32);
            let k = |v: u32| (v * dim >> 8).min(255);
            (d, k(c[0]) << 16 | k(c[1]) << 8 | k(c[2]), c[3])
        });
    }
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), w: f32, c: u32) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).max(0.001);
        self.shape([a.0.min(b.0) - w, a.1.min(b.1) - w, a.0.max(b.0) + w, a.1.max(b.1) + w], c, |x, y| {
            let t = (((x - a.0) * dx + (y - a.1) * dy) / len).clamp(0.0, 1.0);
            (x - a.0 - t * dx).hypot(y - a.1 - t * dy) - w / 2.0
        });
    }
    /// Draws an icon centred on (x, y); `s` is one layout unit in pixels.
    pub fn icon(&mut self, i: Icon, x: f32, y: f32, s: f32, c: u32) {
        let w = 1.6 * s;
        let mut l = |a: f32, b: f32, d: f32, e: f32| self.line((x + a * s, y + b * s), (x + d * s, y + e * s), w, c);
        match i {
            Icon::Plus => { l(-5.0, 0.0, 5.0, 0.0); l(0.0, -5.0, 0.0, 5.0); }
            Icon::Minus => l(-5.0, 0.0, 5.0, 0.0),
            Icon::Close => { l(-4.0, -4.0, 4.0, 4.0); l(-4.0, 4.0, 4.0, -4.0); }
            Icon::Check => { l(-4.0, 0.2, -1.2, 3.0); l(-1.2, 3.0, 4.2, -3.0); }
            Icon::Pencil => { l(-4.0, 4.0, -3.0, 1.5); l(-3.0, 1.5, 3.0, -4.5); l(3.0, -4.5, 4.7, -2.8); l(4.7, -2.8, -1.4, 3.2); l(-1.4, 3.2, -4.0, 4.0); }
            Icon::Left => { l(2.0, -4.0, -2.0, 0.0); l(-2.0, 0.0, 2.0, 4.0); }
            Icon::Right => { l(-2.0, -4.0, 2.0, 0.0); l(2.0, 0.0, -2.0, 4.0); }
            Icon::Sliders => {
                l(-6.0, -3.0, 1.0, -3.0); l(6.0, -3.0, 6.0, -3.0); l(-6.0, 3.0, -6.0, 3.0); l(-1.0, 3.0, 6.0, 3.0);
                for (a, b) in [(3.5, -3.0), (-3.5, 3.0)] {
                    self.shape([x - 8.0 * s, y - 8.0 * s, x + 8.0 * s, y + 8.0 * s], c, |p, q| ((p - x - a * s).hypot(q - y - b * s) - 1.9 * s).abs() - 0.8 * s);
                }
            }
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
