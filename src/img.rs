//! Pictures for the preview: fetched while the window is open, decoded by Windows, kept small.
//! One thread, asleep unless something was asked for. Nothing is written to disk.
use presenceloop_core::json::{self, Value};
use presenceloop_core::live::check_url;
use presenceloop_core::sys::system_fn;
use presenceloop_core::update::get;
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::{mpsc, Arc, Mutex, OnceLock};

/// Colours are multiplied by their opacity, blue in the lowest byte.
pub struct Pic { pub w: i32, pub h: i32, px: Vec<u32> }
impl Pic {
    /// Red, green, blue and opacity between the four nearest points.
    pub fn at(&self, x: f32, y: f32) -> [u32; 4] {
        let (x, y) = (x.clamp(0.0, (self.w - 1) as f32), y.clamp(0.0, (self.h - 1) as f32));
        let (x0, y0) = (x as i32, y as i32);
        let (fx, fy) = (((x - x0 as f32) * 256.0) as u32, ((y - y0 as f32) * 256.0) as u32);
        let p = |x: i32, y: i32| self.px[(y.min(self.h - 1) * self.w + x.min(self.w - 1)) as usize];
        let (a, b, c, d) = (p(x0, y0), p(x0 + 1, y0), p(x0, y0 + 1), p(x0 + 1, y0 + 1));
        [16, 8, 0, 24].map(|s| {
            let v = |c: u32| c >> s & 255;
            ((v(a) * (256 - fx) + v(b) * fx) * (256 - fy) + (v(c) * (256 - fx) + v(d) * fx) * fy) >> 16
        })
    }
    /// A handful of averaged blocks: stretched out, they look like a soft blur.
    fn soft(&self) -> Pic {
        const N: i32 = 5;
        let mut px = Vec::new();
        for y in 0..N {
            for x in 0..N {
                let mut s = [0u32; 4];
                for j in 0..8 {
                    for i in 0..8 {
                        let c = self.at((x as f32 + i as f32 / 8.0) * self.w as f32 / N as f32, (y as f32 + j as f32 / 8.0) * self.h as f32 / N as f32);
                        for k in 0..4 {
                            s[k] += c[k];
                        }
                    }
                }
                let c = s.map(|v| v / 64);
                px.push(c[3] << 24 | c[0] << 16 | c[1] << 8 | c[2]);
            }
        }
        Pic { w: N, h: N, px }
    }
}

#[derive(Clone)]
pub enum Got { Loading, Ready(Arc<Pic>, Arc<Pic>), Failed }
enum Job { Picture(String), List(String), App(String) }
/// A Discord application: its name and the address of its icon, which Discord shows when there is no picture.
#[derive(Clone, Default)]
pub struct App { pub name: String, pub icon: String }
struct Store {
    pics: HashMap<String, Got>,
    /// Pictures uploaded to a Discord application: name and number.
    lists: HashMap<String, Vec<(String, String)>>,
    apps: HashMap<String, App>,
    jobs: mpsc::Sender<Job>,
}
static STORE: OnceLock<Mutex<Store>> = OnceLock::new();

/// `ready` is called from the picture thread each time something arrives.
pub fn start(ready: impl Fn() + Send + 'static) {
    let (jobs, rx) = mpsc::channel();
    let _ = STORE.set(Mutex::new(Store { pics: HashMap::new(), lists: HashMap::new(), apps: HashMap::new(), jobs }));
    let _ = std::thread::Builder::new().stack_size(1 << 20).spawn(move || {
        let put = |f: &dyn Fn(&mut Store)| if let Some(Ok(mut s)) = STORE.get().map(|s| s.lock()) { f(&mut s) };
        for job in rx {
            match job {
                Job::Picture(url) => {
                    let got = get(&url, 12 << 20).ok().and_then(|b| decode(&b)).map_or(Got::Failed, |p| {
                        let soft = Arc::new(p.soft());
                        Got::Ready(Arc::new(p), soft)
                    });
                    put(&|s| { s.pics.insert(url.clone(), got.clone()); });
                }
                Job::App(id) => {
                    let v = get(&format!("https://discord.com/api/v9/applications/{id}/rpc"), 1 << 20).ok().and_then(|b| json::parse(&b));
                    let plain = |s: &&str| !s.is_empty() && s.len() < 80 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
                    let app = v.map_or(App::default(), |v| App {
                        name: v.text("name").unwrap_or("").chars().take(128).collect(),
                        icon: v.text("icon").filter(plain).map_or(String::new(), |i| format!("https://cdn.discordapp.com/app-icons/{id}/{i}.png?size=256")),
                    });
                    put(&|s| { s.apps.insert(id.clone(), app.clone()); });
                }
                Job::List(app) => {
                    let list = get(&format!("https://discord.com/api/v9/oauth2/applications/{app}/assets"), 2 << 20).ok().and_then(|b| json::parse(&b)).map_or(Vec::new(), |v| names(&v));
                    put(&|s| { s.lists.insert(app.clone(), list.clone()); });
                }
            }
            ready();
        }
    });
}
fn names(v: &Value) -> Vec<(String, String)> {
    let Value::Arr(v) = v else { return Vec::new() };
    v.iter().filter_map(|a| Some((a.text("name")?.to_string(), a.text("id")?.to_string()))).filter(|(_, id)| id.bytes().all(|b| b.is_ascii_digit())).take(300).collect()
}
fn with<R>(f: impl FnOnce(&mut Store) -> R) -> Option<R> {
    STORE.get()?.lock().ok().map(|mut s| f(&mut s))
}

/// The picture behind a link, or behind the name of one uploaded to application `app`.
pub fn find(app: &str, key: &str) -> Got {
    let key = key.trim();
    if key.is_empty() || key.contains('{') {
        return Got::Failed;
    }
    let url = if key.contains("://") { check_url(key, 256) } else { uploaded(app).into_iter().find(|a| a.0 == key).map(|a| format!("https://cdn.discordapp.com/app-assets/{app}/{}.png?size=256", a.1)) };
    let Some(url) = url else { return Got::Failed };
    with(|s| {
        if s.pics.len() > 150 {
            s.pics.clear();
        }
        if let Some(g) = s.pics.get(&url) {
            return g.clone();
        }
        s.pics.insert(url.clone(), Got::Loading);
        let _ = s.jobs.send(Job::Picture(url));
        Got::Loading
    }).unwrap_or(Got::Failed)
}
/// Pictures uploaded to the application, once they have arrived.
pub fn uploaded(app: &str) -> Vec<(String, String)> {
    if app.is_empty() || app == presenceloop_core::state::BUILT_IN_APP {
        return Vec::new();
    }
    with(|s| {
        if let Some(l) = s.lists.get(app) {
            return l.clone();
        }
        s.lists.insert(app.to_string(), Vec::new());
        let _ = s.jobs.send(Job::List(app.to_string()));
        Vec::new()
    }).unwrap_or_default()
}
/// Name and icon of an application, empty until they have arrived.
pub fn app(id: &str) -> App {
    if id.is_empty() {
        return App::default();
    }
    with(|s| {
        if let Some(a) = s.apps.get(id) {
            return a.clone();
        }
        s.apps.insert(id.to_string(), App::default());
        let _ = s.jobs.send(Job::App(id.to_string()));
        App::default()
    }).unwrap_or_default()
}
/// Tries again what didn't load, when the window is opened.
pub fn retry() {
    with(|s| {
        s.pics.retain(|_, g| !matches!(g, Got::Failed));
        s.apps.retain(|_, a| !a.name.is_empty());
    });
}

const MAX: i32 = 480;
/// Decodes with GDI+, which ships with Windows: PNG, JPEG, GIF (first frame) and BMP.
/// Large pictures are shrunk; cutting to shape happens when drawing.
pub fn decode(data: &[u8]) -> Option<Pic> {
    type P = *mut c_void;
    #[repr(C)]
    struct Input { version: u32, debug: P, no_thread: i32, no_codecs: i32 }
    macro_rules! f {
        ($dll:literal, $name:literal, $t:ty) => {
            // SAFETY: the types below are the documented signatures.
            unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, $t>(system_fn($dll, concat!($name, "\0").as_ptr())?) }
        };
    }
    let startup = f!("gdiplus.dll", "GdiplusStartup", unsafe extern "system" fn(*mut usize, *const Input, P) -> i32);
    let stream = f!("shlwapi.dll", "SHCreateMemStream", unsafe extern "system" fn(*const u8, u32) -> P);
    let load = f!("gdiplus.dll", "GdipCreateBitmapFromStream", unsafe extern "system" fn(P, *mut P) -> i32);
    let width = f!("gdiplus.dll", "GdipGetImageWidth", unsafe extern "system" fn(P, *mut u32) -> i32);
    let height = f!("gdiplus.dll", "GdipGetImageHeight", unsafe extern "system" fn(P, *mut u32) -> i32);
    let blank = f!("gdiplus.dll", "GdipCreateBitmapFromScan0", unsafe extern "system" fn(i32, i32, i32, i32, *mut u8, *mut P) -> i32);
    let context = f!("gdiplus.dll", "GdipGetImageGraphicsContext", unsafe extern "system" fn(P, *mut P) -> i32);
    let quality = f!("gdiplus.dll", "GdipSetInterpolationMode", unsafe extern "system" fn(P, i32) -> i32);
    let draw = f!("gdiplus.dll", "GdipDrawImageRectRectI", unsafe extern "system" fn(P, P, i32, i32, i32, i32, i32, i32, i32, i32, i32, *const c_void, *const c_void, *const c_void) -> i32);
    let free_context = f!("gdiplus.dll", "GdipDeleteGraphics", unsafe extern "system" fn(P) -> i32);
    let free_image = f!("gdiplus.dll", "GdipDisposeImage", unsafe extern "system" fn(P) -> i32);
    // SAFETY: every object is checked before use and released once; `px` outlives the bitmap drawn into.
    unsafe {
        static STARTED: OnceLock<bool> = OnceLock::new();
        if !*STARTED.get_or_init(|| startup(&mut 0, &Input { version: 1, debug: null_mut(), no_thread: 0, no_codecs: 1 }, null_mut()) == 0) {
            return None;
        }
        let s = stream(data.as_ptr(), u32::try_from(data.len()).ok()?);
        if s.is_null() {
            return None;
        }
        let mut image = null_mut();
        let (mut px, mut size) = (Vec::new(), (0, 0));
        let mut ok = load(s, &mut image) == 0 && !image.is_null();
        if ok {
            let (mut w, mut h) = (0, 0);
            width(image, &mut w);
            height(image, &mut h);
            ok = (1..=8192).contains(&w) && (1..=8192).contains(&h);
            let (w, h) = (w as i32, h as i32);
            // Small enough for the preview, never larger than the picture itself.
            let k = (256.0 / w.min(h).max(1) as f32).min(MAX as f32 / w.max(h).max(1) as f32 * 2.0).min(1.0);
            let (tw, th) = (((w as f32 * k) as i32).clamp(1, 1024), ((h as f32 * k) as i32).clamp(1, 1024));
            size = (tw, th);
            px = vec![0u32; (tw * th) as usize];
            let (mut target, mut g) = (null_mut(), null_mut());
            // 0xE200B: 32 bits per point, colours multiplied by their opacity.
            ok = ok && blank(tw, th, tw * 4, 0xE200B, px.as_mut_ptr() as *mut u8, &mut target) == 0;
            if ok {
                ok = context(target, &mut g) == 0;
                if ok {
                    quality(g, 7);
                    ok = draw(g, image, 0, 0, tw, th, 0, 0, w, h, 2, null(), null(), null()) == 0;
                    free_context(g);
                }
                free_image(target);
            }
            free_image(image);
        }
        // IUnknown::Release is the third entry of every COM object's table.
        let release: unsafe extern "system" fn(P) -> u32 = std::mem::transmute(*(*(s as *const *const usize)).add(2));
        release(s);
        ok.then_some(Pic { w: size.0, h: size.1, px })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PNG: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x04\x00\x00\x00\x04\x08\x06\x00\x00\x00\xa9\xf1\x9e\x7e\x00\x00\x00\x17\x49\x44\x41\x54\x78\x5e\x63\x64\x80\x82\xff\x0c\x20\xc4\xc0\xc0\x04\x13\x80\x01\xc2\x02\x00\x73\xe1\x02\x06\x59\x63\x80\x57\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";
    const GIF: &[u8] = b"\x47\x49\x46\x38\x39\x61\x04\x00\x04\x00\x81\x00\x00\xff\xff\xff\xff\x00\x00\x00\x00\x00\x00\x00\x00\x21\xf9\x04\x01\x00\x00\x00\x00\x2c\x00\x00\x00\x00\x04\x00\x04\x00\x00\x08\x0e\x00\x01\x00\x08\x10\x40\x20\x41\x83\x05\x07\x06\x08\x08\x00\x3b";
    /// The real thing: Windows decodes our own logo.
    #[test]
    fn decodes_png() {
        let p = decode(include_bytes!("../docs/social-preview.png")).expect("decoded");
        assert!(p.at(128.0, 128.0)[3] == 255);
        // The left half is see-through and must stay so.
        for data in [&PNG[..], &GIF[..]] {
            let p = decode(data).expect("decoded");
            assert_eq!((p.at(0.0, 1.0)[3], p.at(3.0, 1.0)), (0, [255, 0, 0, 255]));
        }
        assert!(decode(b"not a picture").is_none() && decode(b"").is_none());
    }
}
