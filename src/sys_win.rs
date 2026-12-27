//! Small wrappers around the Windows calls that have nothing to do with drawing.
use crate::live::Local;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Power::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::Time::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

/// NUL-terminated UTF-16. Inner NULs are dropped so nothing gets silently cut.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().filter(|c| *c != 0).chain([0]).collect()
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub fn local_now() -> Local {
    // SAFETY: fills a plain struct.
    let t = unsafe {
        let mut t: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    Local { y: t.wYear as i64, mo: t.wMonth as u32, d: t.wDay as u32, h: t.wHour as u32, mi: t.wMinute as u32, s: t.wSecond as u32, wd: t.wDayOfWeek as u32 }
}

/// Local wall-clock time to Unix milliseconds, honouring daylight saving for that date.
pub fn to_utc(l: Local) -> Option<i64> {
    let t = SYSTEMTIME { wYear: l.y as u16, wMonth: l.mo as u16, wDay: l.d as u16, wHour: l.h as u16, wMinute: l.mi as u16, wSecond: l.s as u16, wDayOfWeek: 0, wMilliseconds: 0 };
    // SAFETY: all pointers are to live plain structs; null selects the current time zone.
    unsafe {
        let mut u: SYSTEMTIME = std::mem::zeroed();
        let mut f: FILETIME = std::mem::zeroed();
        if TzSpecificLocalTimeToSystemTime(null(), &t, &mut u) == 0 || SystemTimeToFileTime(&u, &mut f) == 0 {
            return None;
        }
        Some((ft(&f) / 10_000) as i64 - 11_644_473_600_000)
    }
}

fn ft(f: &FILETIME) -> u64 {
    (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
}

/// (idle, total) processor time so far.
pub fn cpu_times() -> (u64, u64) {
    // SAFETY: fills plain structs.
    unsafe {
        let (mut i, mut k, mut u): (FILETIME, FILETIME, FILETIME) = std::mem::zeroed();
        GetSystemTimes(&mut i, &mut k, &mut u);
        (ft(&i), ft(&k) + ft(&u))
    }
}
pub fn ram_percent() -> u32 {
    // SAFETY: dwLength is set as documented.
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        GlobalMemoryStatusEx(&mut m);
        m.dwMemoryLoad
    }
}
pub fn battery() -> Option<u32> {
    // SAFETY: fills a plain struct.
    unsafe {
        let mut b: SYSTEM_POWER_STATUS = std::mem::zeroed();
        (GetSystemPowerStatus(&mut b) != 0 && b.BatteryFlag & 128 == 0 && b.BatteryLifePercent <= 100).then_some(b.BatteryLifePercent as u32)
    }
}
pub fn uptime_s() -> u64 {
    // SAFETY: no arguments.
    unsafe { GetTickCount64() / 1000 }
}
/// Seconds since the last key press or mouse move (only the time, not what it was).
pub fn idle_s() -> u32 {
    // SAFETY: cbSize is set as documented.
    unsafe {
        let mut l = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if GetLastInputInfo(&mut l) == 0 { 0 } else { GetTickCount().wrapping_sub(l.dwTime) / 1000 }
    }
}

/// Lower-case names of running programs. Names only; no process is opened.
pub fn running() -> Vec<String> {
    processes().into_iter().map(|p| p.1).collect()
}
fn processes() -> Vec<(u32, String)> {
    let mut out = Vec::new();
    // SAFETY: standard Toolhelp walk; szExeFile is NUL-terminated within its fixed array.
    unsafe {
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if s == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(s, &mut e);
        while ok != 0 {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            out.push((e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase()));
            ok = Process32NextW(s, &mut e);
        }
        CloseHandle(s);
    }
    out
}

/// Programs with a window people can see: (window title, lower-case exe name). For the app picker.
pub fn windowed_programs() -> Vec<(String, String)> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn each(h: HWND, out: LPARAM) -> BOOL {
        let out = &mut *(out as *mut Vec<(String, u32)>);
        let mut b = [0u16; 128];
        if IsWindowVisible(h) != 0 && GetWindow(h, GW_OWNER).is_null() {
            let n = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32);
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            if n > 0 && pid != GetCurrentProcessId() {
                out.push((String::from_utf16_lossy(&b[..n as usize]), pid));
            }
        }
        1
    }
    let mut found: Vec<(String, u32)> = Vec::new();
    // SAFETY: the callback only runs during this call, while `found` is alive.
    unsafe { EnumWindows(Some(each), &mut found as *mut _ as LPARAM) };
    let names = processes();
    let mut out: Vec<(String, String)> = Vec::new();
    for (title, pid) in found {
        if let Some((_, exe)) = names.iter().find(|p| p.0 == pid) {
            if !out.iter().any(|o| o.1 == *exe) {
                out.push((title, exe.clone()));
            }
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}
/// The language Windows is shown in, such as "fr-CH".
pub fn language() -> String {
    let mut b = [0u16; 85];
    // SAFETY: the buffer has the documented maximum size.
    let n = unsafe { windows_sys::Win32::Globalization::GetUserDefaultLocaleName(b.as_mut_ptr(), b.len() as i32) };
    String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize])
}

/// Unpredictable bytes from the system.
pub fn random(b: &mut [u8]) -> bool {
    let Some(f) = system_fn("bcrypt.dll", b"BCryptGenRandom\0".as_ptr()) else { return false };
    // SAFETY: documented signature; flag 2 uses the system's own generator, which needs no handle.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, *mut u8, u32, u32) -> i32 = std::mem::transmute(f);
        f(null_mut(), b.as_mut_ptr(), b.len() as u32, 2) == 0
    }
}

/// Looks up an optional function in a DLL loaded strictly from the Windows folder.
pub fn system_fn(dll: &str, name: *const u8) -> Option<unsafe extern "system" fn() -> isize> {
    let d = wide(dll);
    // SAFETY: loads a system DLL by name from System32 only; it stays loaded.
    unsafe {
        let m = LoadLibraryExW(d.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if m.is_null() { None } else { GetProcAddress(m, name) }
    }
}
/// Windows build number, e.g. 19045.
pub fn build() -> u32 {
    let Some(f) = system_fn("ntdll.dll", b"RtlGetVersion\0".as_ptr()) else { return 0 };
    // SAFETY: documented signature: RtlGetVersion(POSVERSIONINFOW).
    unsafe {
        let f: unsafe extern "system" fn(*mut OSVERSIONINFOW) -> i32 = std::mem::transmute(f);
        let mut v: OSVERSIONINFOW = std::mem::zeroed();
        v.dwOSVersionInfoSize = std::mem::size_of::<OSVERSIONINFOW>() as u32;
        f(&mut v);
        v.dwBuildNumber
    }
}

pub fn windows_is_dark() -> bool {
    let (k, v) = (wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), wide("AppsUseLightTheme"));
    let (mut n, mut len) = (1u32, 4u32);
    // SAFETY: reads one DWORD into `n`.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), RRF_RT_REG_DWORD, null_mut(), &mut n as *mut u32 as *mut c_void, &mut len) == 0 && n == 0 }
}

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
pub fn startup_enabled(name: &str) -> bool {
    let (k, v) = (wide(RUN), wide(name));
    // SAFETY: only asks whether the value exists.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == 0 }
}
/// Adds or removes our own "run at sign-in" entry for this Windows user.
pub fn set_startup(name: &str, command: Option<&str>) -> bool {
    let (k, v) = (wide(RUN), wide(name));
    // SAFETY: strings are NUL-terminated and sizes are in bytes.
    unsafe {
        match command {
            Some(c) => {
                let c = wide(c);
                RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), REG_SZ, c.as_ptr() as *const c_void, c.len() as u32 * 2) == 0
            }
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr()) == 0,
        }
    }
}

/// Settings live next to the program if a file is already there (portable), otherwise in AppData.
pub fn config_path(instance: &str) -> PathBuf {
    let file = if instance.is_empty() { "PresenceLoop.ini".to_string() } else { format!("PresenceLoop-{instance}.ini") };
    if let Some(p) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(&file))) {
        if p.exists() {
            return p;
        }
    }
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("PresenceLoop").join(file)
}
/// Settings from the early builds, when the app was called TinyPresence.
pub fn old_config_path(instance: &str) -> Option<PathBuf> {
    let file = if instance.is_empty() { "TinyPresence.ini".to_string() } else { format!("TinyPresence-{instance}.ini") };
    let portable = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(&file)));
    let roaming = std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("TinyPresence").join(&file));
    [portable, roaming].into_iter().flatten().find(|p| p.exists())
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
