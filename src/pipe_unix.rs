//! Discord's local socket on macOS (and Linux).
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::time::Duration;

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}
#[cfg(target_os = "macos")]
type Count = u32;
#[cfg(not(target_os = "macos"))]
type Count = std::ffi::c_ulong;
extern "C" {
    fn poll(fds: *mut PollFd, count: Count, ms: i32) -> i32;
}
const POLLIN: i16 = 1;

/// Which of the sockets have something to read (or were closed) before the time is up.
fn ready<const N: usize>(fds: [i32; N], ms: Option<u32>) -> [bool; N] {
    let mut p = fds.map(|fd| PollFd { fd, events: POLLIN, revents: 0 });
    // SAFETY: `p` is a live array of N entries.
    let n = unsafe { poll(p.as_mut_ptr(), N as Count, ms.map_or(-1, |m| m.min(i32::MAX as u32) as i32)) };
    p.map(|p| n > 0 && p.revents != 0)
}

pub enum Got<'a> {
    Data(&'a [u8]),
    Nothing,
    Closed,
}

/// Lets other threads interrupt a wait.
pub struct Wake {
    tx: UnixStream,
    rx: UnixStream,
}
impl Wake {
    pub fn new() -> Option<Wake> {
        let (tx, rx) = UnixStream::pair().ok()?;
        tx.set_nonblocking(true).ok()?;
        rx.set_nonblocking(true).ok()?;
        Some(Wake { tx, rx })
    }
    pub fn signal(&self) {
        let _ = (&self.tx).write(&[1]); // full means a signal is already waiting
    }
    fn clear(&self) {
        let mut b = [0; 64];
        while matches!((&self.rx).read(&mut b), Ok(64)) {}
    }
    pub fn sleep(&self, ms: Option<u32>) {
        ready([self.rx.as_raw_fd()], ms);
        self.clear();
    }
}

pub struct Pipe {
    s: UnixStream,
    buf: [u8; 4096],
}
impl Pipe {
    pub fn open(which: usize) -> Option<Pipe> {
        let mut dirs: Vec<std::path::PathBuf> =
            ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter().filter_map(std::env::var_os).map(Into::into).collect();
        dirs.push("/tmp".into());
        dirs.dedup();
        let s = (0..10)
            .flat_map(|n| dirs.iter().map(move |d| d.join(format!("discord-ipc-{n}"))))
            .filter_map(|p| UnixStream::connect(p).ok())
            .nth(which.saturating_sub(1))?;
        s.set_write_timeout(Some(Duration::from_secs(5))).ok()?;
        Some(Pipe { s, buf: [0; 4096] })
    }
    pub fn write(&self, op: u32, body: &str) -> bool {
        let mut b = Vec::with_capacity(8 + body.len());
        b.extend_from_slice(&op.to_le_bytes());
        b.extend_from_slice(&(body.len() as u32).to_le_bytes());
        b.extend_from_slice(body.as_bytes());
        (&self.s).write_all(&b).is_ok()
    }
    /// Sleeps until Discord says something, `wake` is signalled or the time is up.
    pub fn wait(&mut self, wake: &Wake, ms: Option<u32>) -> Got<'_> {
        let [data, woken] = ready([self.s.as_raw_fd(), wake.rx.as_raw_fd()], ms);
        if woken {
            wake.clear();
        }
        if !data {
            return Got::Nothing;
        }
        match self.s.read(&mut self.buf) {
            Ok(0) | Err(_) => Got::Closed,
            Ok(n) => Got::Data(&self.buf[..n]),
        }
    }
}
