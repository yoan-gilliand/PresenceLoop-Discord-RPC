//! Optional updates from this project's GitHub releases. On Windows this is the only code
//! that uses the internet; on the Mac it is `mac/Updates.swift`.
//!
//! Each release has `latest.txt` ("1.3.0 <sha-256 of the program>") next to `PresenceLoop.exe`.
//! Nothing is downloaded or replaced until the user asks for it.
#[cfg(windows)]
use std::sync::Mutex;

#[cfg(windows)]
const RELEASES: &str = match option_env!("PRESENCELOOP_RELEASES") {
    Some(test_server) => test_server,
    None => "https://github.com/yoan-gilliand/PresenceLoop-Discord-RPC/releases",
};
pub const PAGE: &str = "https://github.com/yoan-gilliand/PresenceLoop-Discord-RPC/releases/latest";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(windows)]
#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Unknown,
    Current,
    Available { version: String, hash: String },
    Downloading,
    /// The new program is in place; restart to use it.
    Installed,
    Failed(String),
}
#[cfg(windows)]
static STATE: Mutex<State> = Mutex::new(State::Unknown);
#[cfg(windows)]
pub fn state() -> State {
    STATE.lock().map(|s| s.clone()).unwrap_or(State::Unknown)
}
#[cfg(windows)]
fn set(s: State) {
    if let Ok(mut g) = STATE.lock() {
        *g = s;
    }
}

fn numbers(v: &str) -> Option<[u32; 3]> {
    let mut it = v.split('.').map(|p| if p.len() <= 6 && !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) { p.parse().ok() } else { None });
    let v = [it.next()??, it.next()??, it.next()??];
    it.next().is_none().then_some(v)
}
/// Reads `latest.txt`; None if it is malformed.
fn parse(text: &str) -> Option<(String, String)> {
    let mut w = text.split_whitespace();
    let (v, h) = (w.next()?, w.next()?.to_ascii_lowercase());
    numbers(v)?;
    (h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()) && w.next().is_none()).then(|| (v.to_string(), h))
}

/// The version and hash in `latest.txt`, if newer than this program.
pub fn newer(text: &str) -> Option<(String, String)> {
    parse(text).filter(|(v, _)| numbers(v) > numbers(VERSION))
}

pub fn sha256(data: &[u8]) -> String {
    // Constants from FIPS 180-4: fractional parts of the cube and square roots of the first primes.
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be,
        0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa,
        0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85,
        0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3,
        0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f,
        0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, b) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let a = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ w[i - 15] >> 3;
            let b = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ w[i - 2] >> 10;
            w[i] = w[i - 16].wrapping_add(a).wrapping_add(w[i - 7]).wrapping_add(b);
        }
        let mut s = h;
        for i in 0..64 {
            let e = s[4].rotate_right(6) ^ s[4].rotate_right(11) ^ s[4].rotate_right(25);
            let t = s[7].wrapping_add(e).wrapping_add(s[4] & s[5] ^ !s[4] & s[6]).wrapping_add(K[i]).wrapping_add(w[i]);
            let a = s[0].rotate_right(2) ^ s[0].rotate_right(13) ^ s[0].rotate_right(22);
            let u = a.wrapping_add(s[0] & s[1] ^ s[0] & s[2] ^ s[1] & s[2]);
            s = [t.wrapping_add(u), s[0], s[1], s[2], s[3].wrapping_add(t), s[4], s[5], s[6]];
        }
        for (a, b) in h.iter_mut().zip(s) {
            *a = a.wrapping_add(b);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[cfg(windows)]
pub use win::{check, clean, get, install, request};

#[cfg(windows)]
mod win {
    use super::*;
    use crate::sys::{system_fn, wide};
    use std::ffi::c_void;
    use std::path::{Path, PathBuf};
    use std::ptr::{null, null_mut};

    type H = *mut c_void;
    /// Closes a WinHTTP handle when dropped.
    struct Handle(H, unsafe extern "system" fn(H) -> i32);
    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: we own the handle and close it once.
            unsafe { (self.1)(self.0) };
        }
    }
    const NO_NET: &str = "Windows' web component isn't available.";

    /// Downloads a page or file with Windows' own HTTPS client, which checks certificates.
    pub fn get(url: &str, max: usize) -> Result<Vec<u8>, String> {
        request("GET", url, "", b"", max)
    }
    /// `headers` are complete lines, each ending in a line break.
    pub fn request(method: &str, url: &str, headers: &str, body: &[u8], max: usize) -> Result<Vec<u8>, String> {
        let (secure, rest) = match (url.strip_prefix("https://"), url.strip_prefix("http://")) {
            (Some(r), _) => (true, r),
            (_, Some(r)) => (false, r),
            _ => return Err("Bad address.".into()),
        };
        let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let (host, port) = match host.split_once(':') {
            Some((h, p)) => (h, p.parse().map_err(|_| "Bad address.")?),
            None => (host, if secure { 443 } else { 80 }),
        };
        // Looked up in the Windows folder only, and only when an update check really happens.
        macro_rules! f {
            ($name:literal, $t:ty) => {
                // SAFETY: the types below are WinHTTP's documented signatures.
                unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, $t>(system_fn("winhttp.dll", concat!($name, "\0").as_ptr()).ok_or(NO_NET)?) }
            };
        }
        let open = f!("WinHttpOpen", unsafe extern "system" fn(*const u16, u32, *const u16, *const u16, u32) -> H);
        let close = f!("WinHttpCloseHandle", unsafe extern "system" fn(H) -> i32);
        let timeouts = f!("WinHttpSetTimeouts", unsafe extern "system" fn(H, i32, i32, i32, i32) -> i32);
        let connect = f!("WinHttpConnect", unsafe extern "system" fn(H, *const u16, u16, u32) -> H);
        let open_request = f!("WinHttpOpenRequest", unsafe extern "system" fn(H, *const u16, *const u16, *const u16, *const u16, *const *const u16, u32) -> H);
        let send = f!("WinHttpSendRequest", unsafe extern "system" fn(H, *const u16, u32, *const c_void, u32, u32, usize) -> i32);
        let receive = f!("WinHttpReceiveResponse", unsafe extern "system" fn(H, *mut c_void) -> i32);
        let header = f!("WinHttpQueryHeaders", unsafe extern "system" fn(H, u32, *const u16, *mut c_void, *mut u32, *mut u32) -> i32);
        let read = f!("WinHttpReadData", unsafe extern "system" fn(H, *mut c_void, u32, *mut u32) -> i32);
        let (agent, host, path, method, headers) = (wide(&format!("PresenceLoop/{VERSION}")), wide(host), wide(path), wide(method), wide(headers));
        const OFFLINE: &str = "Couldn't reach GitHub.";
        // SAFETY: strings are NUL-terminated and outlive the calls; handles are checked and owned.
        unsafe {
            let own = |h: H| if h.is_null() { Err(OFFLINE.to_string()) } else { Ok(Handle(h, close)) };
            // 4: use the system's proxy settings (Windows 8.1 and later); 0: older default.
            let mut s = open(agent.as_ptr(), 4, null(), null(), 0);
            if s.is_null() {
                s = open(agent.as_ptr(), 0, null(), null(), 0);
            }
            let s = own(s)?;
            timeouts(s.0, 15_000, 15_000, 15_000, 30_000);
            let c = own(connect(s.0, host.as_ptr(), port, 0))?;
            // 0x00800000: HTTPS. Redirects are followed, but WinHTTP never goes from https to http.
            let r = own(open_request(c.0, method.as_ptr(), path.as_ptr(), null(), null(), null(), if secure { 0x0080_0000 } else { 0 }))?;
            let lines = if headers.len() > 1 { headers.as_ptr() } else { null() };
            if send(r.0, lines, headers.len() as u32 - 1, if body.is_empty() { null() } else { body.as_ptr() as *const c_void }, body.len() as u32, body.len() as u32, 0) == 0 || receive(r.0, null_mut()) == 0 {
                return Err(OFFLINE.into());
            }
            let (mut status, mut len) = (0u32, 4u32);
            header(r.0, 19 | 0x2000_0000, null(), &mut status as *mut u32 as *mut c_void, &mut len, null_mut());
            if status != 200 {
                return Err(format!("GitHub answered with error {status}."));
            }
            let mut out = Vec::new();
            let mut buf = vec![0u8; 32 * 1024];
            loop {
                let mut n = 0;
                if read(r.0, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut n) == 0 {
                    return Err("The download was interrupted.".into());
                }
                if n == 0 {
                    return Ok(out);
                }
                out.extend_from_slice(&buf[..(n as usize).min(buf.len())]);
                if out.len() > max {
                    return Err("The download is larger than expected.".into());
                }
            }
        }
    }

    /// Looks for a newer release in the background, then calls `done`.
    pub fn check(done: impl FnOnce() + Send + 'static) {
        if matches!(state(), State::Downloading | State::Installed) {
            return;
        }
        std::thread::spawn(move || {
            let found = get(&format!("{RELEASES}/latest/download/latest.txt"), 4096)
                .and_then(|b| parse(&String::from_utf8_lossy(&b)).ok_or("The release information is damaged.".into()));
            set(match found {
                Ok((version, hash)) if numbers(&version) > numbers(VERSION) => State::Available { version, hash },
                Ok(_) => State::Current,
                Err(e) => State::Failed(e),
            });
            done();
        });
    }

    fn beside(exe: &Path, ext: &str) -> PathBuf {
        let mut n = exe.as_os_str().to_owned();
        n.push(ext);
        n.into()
    }

    /// Downloads the release that `check` found, verifies it and swaps it in.
    pub fn install(done: impl FnOnce() + Send + 'static) {
        let State::Available { version, hash } = state() else { return };
        set(State::Downloading);
        std::thread::spawn(move || {
            let work = || -> Result<(), String> {
                let b = get(&format!("{RELEASES}/download/v{version}/PresenceLoop.exe"), 32 << 20)?;
                if !b.starts_with(b"MZ") || sha256(&b) != hash {
                    return Err("The download doesn't match the release, so it wasn't installed.".into());
                }
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                let (new, old) = (beside(&exe, ".new"), beside(&exe, ".old"));
                let denied = |e: std::io::Error| format!("Couldn't replace the program: {e}");
                std::fs::write(&new, &b).map_err(denied)?;
                // Windows lets a running program be renamed, just not overwritten.
                std::fs::rename(&exe, &old).map_err(denied)?;
                std::fs::rename(&new, &exe).map_err(|e| {
                    let _ = std::fs::rename(&old, &exe);
                    denied(e)
                })
            };
            set(match work() {
                Ok(()) => State::Installed,
                Err(e) => State::Failed(e),
            });
            done();
        });
    }

    /// Removes the previous version left behind by an update.
    pub fn clean() {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::fs::remove_file(beside(&exe, ".old"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hashes() {
        assert_eq!(sha256(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256(&vec![b'a'; 1_000_000]), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
    }
    #[test]
    fn versions() {
        assert!(numbers("1.10.0") > numbers("1.9.9"));
        for v in ["1.2", "1.2.3.4", "1.2.x", "", "-1.0.0", "1..2", "9999999.0.0", "+1.0.0"] {
            assert!(numbers(v).is_none(), "{v}");
        }
        assert!(numbers(VERSION).is_some());
        let h = "A".repeat(64);
        assert_eq!(parse(&format!("1.3.0 {h}\n")), Some(("1.3.0".into(), "a".repeat(64))));
        for t in ["", "1.3.0", "<html> x", &format!("1.3.0 {h} x"), &format!("1.3 {h}"), &format!("1.3.0 {}", &h[1..])] {
            assert!(parse(t).is_none(), "{t}");
        }
    }
    /// The real thing: HTTPS to GitHub, with a redirect to another host.
    #[cfg(windows)]
    #[test]
    fn https_download() {
        let b = win::get("https://github.com/yoan-gilliand/PresenceLoop-Discord-RPC/raw/main/LICENSE", 100_000).expect("download");
        assert!(b.starts_with(b"MIT License"));
        assert!(win::get("https://github.com/yoan-gilliand/PresenceLoop-Discord-RPC/raw/main/missing", 100_000).unwrap_err().contains("404"));
        assert!(win::get("https://github.com/yoan-gilliand/PresenceLoop-Discord-RPC/raw/main/LICENSE", 10).is_err());
    }
}
