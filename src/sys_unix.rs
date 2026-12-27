//! What the core needs to know about the computer. On the Mac, the Swift side supplies most of it.
use crate::live::Local;
use std::ffi::{c_char, c_int, c_long};
use std::sync::Mutex;

/// Filled in by the interface before each decision.
#[derive(Clone, Default)]
pub struct Facts {
    pub cpu: (u64, u64),
    pub ram: u32,
    pub battery: Option<u32>,
    pub uptime_s: u64,
    pub idle_s: u32,
    /// Lower-case names ending in ".exe", so that rules read the same as on Windows.
    pub running: Vec<String>,
}
pub static FACTS: Mutex<Facts> = Mutex::new(Facts { cpu: (0, 0), ram: 0, battery: None, uptime_s: 0, idle_s: 0, running: Vec::new() });
fn facts() -> Facts {
    FACTS.lock().map(|f| f.clone()).unwrap_or_default()
}
pub fn cpu_times() -> (u64, u64) {
    facts().cpu
}
pub fn ram_percent() -> u32 {
    facts().ram
}
pub fn battery() -> Option<u32> {
    facts().battery
}
pub fn uptime_s() -> u64 {
    facts().uptime_s
}
pub fn idle_s() -> u32 {
    facts().idle_s
}
pub fn running() -> Vec<String> {
    facts().running
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// `struct tm`, identical on 64-bit macOS and Linux.
#[repr(C)]
struct Tm {
    sec: c_int,
    min: c_int,
    hour: c_int,
    mday: c_int,
    mon: c_int,
    year: c_int,
    wday: c_int,
    yday: c_int,
    isdst: c_int,
    gmtoff: c_long,
    zone: *const c_char,
}
extern "C" {
    fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    fn mktime(t: *mut Tm) -> i64;
}
const ZERO: Tm = Tm { sec: 0, min: 0, hour: 0, mday: 0, mon: 0, year: 0, wday: 0, yday: 0, isdst: -1, gmtoff: 0, zone: std::ptr::null() };

pub fn local_now() -> Local {
    let (now, mut t) = (now_ms() / 1000, ZERO);
    // SAFETY: both pointers are to live values of the documented types.
    unsafe { localtime_r(&now, &mut t) };
    Local { y: t.year as i64 + 1900, mo: t.mon as u32 + 1, d: t.mday as u32, h: t.hour as u32, mi: t.min as u32, s: t.sec as u32, wd: t.wday as u32 }
}
/// Local wall-clock time to Unix milliseconds, honouring daylight saving for that date.
pub fn to_utc(l: Local) -> Option<i64> {
    let mut t = Tm { sec: l.s as c_int, min: l.mi as c_int, hour: l.h as c_int, mday: l.d as c_int, mon: l.mo as c_int - 1, year: l.y as c_int - 1900, ..ZERO };
    // SAFETY: `t` is a live, fully initialised struct tm.
    let s = unsafe { mktime(&mut t) };
    (s != -1).then_some(s * 1000)
}

/// Unpredictable bytes from the system.
pub fn random(b: &mut [u8]) -> bool {
    use std::io::Read;
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(b)).is_ok()
}
/// Writes to a temporary file first, so a crash or full disk can't destroy existing settings.
pub fn save(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}
