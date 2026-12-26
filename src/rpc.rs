//! The connection to the Discord app on this PC, over its local named pipe.
//! One thread, asleep unless Discord says something or the status changes.
use crate::json::{self, quote};
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::IO::*;

#[derive(Clone, Default)]
struct Want {
    on: bool,
    app_id: String,
    pipe: usize,
    /// JSON activity, or None to show nothing while staying connected.
    activity: Option<String>,
    version: u64,
    quit: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Off,
    Waiting,
    Connecting,
    Connected(String),
    Failed(String),
}

struct Shared {
    want: Mutex<Want>,
    status: Mutex<(Status, Option<String>)>,
    wake: usize,
}
static SHARED: OnceLock<Shared> = OnceLock::new();
static SESSIONS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// How many times Discord has accepted a connection; lets the UI notice quick reconnects.
pub fn sessions() -> u32 {
    SESSIONS.load(std::sync::atomic::Ordering::Relaxed)
}

const MAX_FRAME: usize = 1 << 20;
/// Discord accepts about 5 updates per 20 seconds.
const MIN_GAP: Duration = Duration::from_secs(4);

pub fn start(notify: impl Fn() + Send + 'static) -> Option<std::thread::JoinHandle<()>> {
    // SAFETY: plain auto-reset event; lives until the process ends.
    let wake = unsafe { CreateEventW(null(), 0, 0, null()) };
    if wake.is_null() {
        return None;
    }
    let shared = Shared { want: Mutex::default(), status: Mutex::new((Status::Off, None)), wake: wake as usize };
    SHARED.set(shared).ok()?;
    std::thread::Builder::new().stack_size(256 * 1024).spawn(move || run(&notify)).ok()
}

fn update(f: impl FnOnce(&mut Want)) {
    if let Some(s) = SHARED.get() {
        if let Ok(mut w) = s.want.lock() {
            f(&mut w);
            w.version += 1;
        }
        // SAFETY: the event handle is valid for the life of the process.
        unsafe { SetEvent(s.wake as HANDLE) };
    }
}
pub fn set(on: bool, app_id: &str, pipe: usize, activity: Option<String>) {
    update(|w| {
        w.on = on;
        w.app_id = app_id.to_string();
        w.pipe = pipe;
        w.activity = activity;
    });
}
pub fn quit() {
    update(|w| w.quit = true);
}
/// Connection state, and Discord's complaint about the last update if there was one.
pub fn status() -> (Status, Option<String>) {
    SHARED.get().and_then(|s| s.status.lock().ok().map(|g| g.clone())).unwrap_or((Status::Off, None))
}

fn want() -> Want {
    SHARED.get().and_then(|s| s.want.lock().ok().map(|g| g.clone())).unwrap_or_default()
}

/// Owns a Win32 handle.
struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: we own the handle and close it exactly once.
        unsafe { CloseHandle(self.0) };
    }
}

/// An open pipe with at most one read in flight. The buffer and OVERLAPPED are boxed so their
/// addresses stay fixed, and Drop waits for Windows to let go of them before they are freed.
struct Pipe {
    file: Handle,
    event: Handle,
    write_event: Handle,
    buf: Box<[u8; 4096]>,
    ov: Box<OVERLAPPED>,
    pending: bool,
}

impl Pipe {
    fn open(which: usize) -> Option<Pipe> {
        let mut skip = which.saturating_sub(1);
        for n in 0..10 {
            let name: Vec<u16> = format!("\\\\.\\pipe\\discord-ipc-{n}\0").encode_utf16().collect();
            // SQOS identification: whoever owns the pipe cannot act with our Windows account.
            // SAFETY: `name` is NUL-terminated and outlives the call.
            let h = unsafe {
                CreateFileW(name.as_ptr(), GENERIC_READ | GENERIC_WRITE, 0, null(), OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, null_mut())
            };
            if h == INVALID_HANDLE_VALUE {
                continue;
            }
            let file = Handle(h);
            if skip > 0 {
                skip -= 1;
                continue;
            }
            // SAFETY: plain manual-reset events.
            let (e, w) = unsafe { (CreateEventW(null(), 1, 0, null()), CreateEventW(null(), 1, 0, null())) };
            if e.is_null() || w.is_null() {
                return None;
            }
            // SAFETY: OVERLAPPED is plain data for which zero is the documented initial state.
            let ov = Box::new(unsafe { std::mem::zeroed() });
            return Some(Pipe { file, event: Handle(e), write_event: Handle(w), buf: Box::new([0; 4096]), ov, pending: false });
        }
        None
    }

    /// Starts a read if none is running; its completion signals `event`.
    fn begin_read(&mut self) -> bool {
        if self.pending {
            return true;
        }
        // SAFETY: buffer and OVERLAPPED are heap-pinned and kept alive until completion (see Drop).
        unsafe {
            *self.ov = std::mem::zeroed();
            self.ov.hEvent = self.event.0;
            let ok = ReadFile(self.file.0, self.buf.as_mut_ptr(), self.buf.len() as u32, null_mut(), &mut *self.ov);
            self.pending = ok != 0 || GetLastError() == ERROR_IO_PENDING;
        }
        self.pending
    }

    fn end_read(&mut self) -> Option<&[u8]> {
        let mut n = 0;
        // SAFETY: only called when `pending`, with the same OVERLAPPED as begin_read.
        let ok = unsafe { GetOverlappedResult(self.file.0, &*self.ov, &mut n, 1) };
        self.pending = false;
        (ok != 0 && n > 0).then(|| &self.buf[..(n as usize).min(4096)])
    }

    fn write(&self, op: u32, body: &str) -> bool {
        let mut b = Vec::with_capacity(8 + body.len());
        b.extend_from_slice(&op.to_le_bytes());
        b.extend_from_slice(&(body.len() as u32).to_le_bytes());
        b.extend_from_slice(body.as_bytes());
        // SAFETY: `b` and `ov` outlive the operation: we always wait for it to finish or be cancelled.
        unsafe {
            let mut ov: OVERLAPPED = std::mem::zeroed();
            ov.hEvent = self.write_event.0;
            let mut n = 0;
            if WriteFile(self.file.0, b.as_ptr(), b.len() as u32, null_mut(), &mut ov) == 0 {
                if GetLastError() != ERROR_IO_PENDING {
                    return false;
                }
                if WaitForSingleObject(self.write_event.0, 5000) != WAIT_OBJECT_0 {
                    CancelIoEx(self.file.0, &ov);
                }
            }
            GetOverlappedResult(self.file.0, &ov, &mut n, 1) != 0 && n as usize == b.len()
        }
    }
}
impl Drop for Pipe {
    fn drop(&mut self) {
        if self.pending {
            let mut n = 0;
            // SAFETY: cancels our own read and waits, so the kernel no longer touches the buffers.
            unsafe {
                CancelIoEx(self.file.0, &*self.ov);
                GetOverlappedResult(self.file.0, &*self.ov, &mut n, 1);
            }
        }
    }
}

enum End {
    /// Settings changed in a way that needs a new connection (or we were switched off).
    Changed,
    Lost,
    /// Discord refused; retrying the same thing is pointless.
    Refused(String),
}

fn run(notify: &dyn Fn()) {
    let Some(shared) = SHARED.get() else { return };
    let wake = shared.wake as HANDLE;
    let report = |s: Status, note: Option<String>| {
        if let Ok(mut g) = shared.status.lock() {
            // "Connected" always gets through: the UI must answer each new session.
            if *g == (s.clone(), note.clone()) && !matches!(s, Status::Connected(_)) {
                return;
            }
            *g = (s, note);
        }
        notify();
    };
    // SAFETY: waiting on our own event.
    let sleep = |ms: u32| unsafe { WaitForSingleObject(wake, ms) };
    let mut backoff = 5;
    loop {
        let w = want();
        if w.quit {
            return;
        }
        if !w.on || w.app_id.is_empty() {
            report(Status::Off, None);
            sleep(INFINITE);
            continue;
        }
        let Some(mut pipe) = Pipe::open(w.pipe) else {
            // Discord isn't running. Look again every few seconds, slowing down to once a minute.
            report(Status::Waiting, None);
            let until = Instant::now() + Duration::from_secs(backoff);
            backoff = (backoff * 2).min(60);
            wait_until(until, &w, &sleep);
            continue;
        };
        report(Status::Connecting, None);
        let (end, ready) = session(&mut pipe, &w, wake, &report);
        drop(pipe);
        if ready {
            backoff = 5;
        }
        match end {
            End::Changed => {}
            End::Lost => {
                report(Status::Waiting, None);
                wait_until(Instant::now() + Duration::from_secs(backoff), &w, &sleep);
                backoff = (backoff * 2).min(60);
            }
            End::Refused(m) => {
                report(Status::Failed(m), None);
                while !differs(&want(), &w) {
                    sleep(INFINITE);
                }
            }
        }
    }
}

fn differs(a: &Want, b: &Want) -> bool {
    a.quit || a.on != b.on || a.app_id != b.app_id || a.pipe != b.pipe
}
/// Sleeps until the time, but returns early if a setting that matters changed.
fn wait_until(t: Instant, w: &Want, sleep: &dyn Fn(u32) -> u32) {
    loop {
        let left = t.saturating_duration_since(Instant::now()).as_millis() as u32;
        if left == 0 || differs(&want(), w) {
            return;
        }
        sleep(left);
    }
}

fn session(p: &mut Pipe, start: &Want, wake: HANDLE, report: &dyn Fn(Status, Option<String>)) -> (End, bool) {
    let mut hello = String::from("{\"v\":1,\"client_id\":");
    quote(&mut hello, &start.app_id);
    hello.push('}');
    if !p.write(0, &hello) {
        return (End::Lost, false);
    }
    let opened = Instant::now();
    let mut inbox: Vec<u8> = Vec::new();
    // Once ready: who we are, and the settings version the UI had not yet refreshed.
    let mut ready: Option<(String, u64)> = None;
    let mut sent: Option<Option<String>> = None;
    let mut last_send: Option<Instant> = None;
    let mut nonce = 0u32;
    let fail = |r: &Option<(String, u64)>, e| (e, r.is_some());
    loop {
        let w = want();
        if differs(&w, start) {
            if ready.is_some() {
                p.write(2, "{}"); // polite goodbye; closing the pipe clears the status either way
            }
            return fail(&ready, End::Changed);
        }
        let mut timeout = INFINITE;
        match &ready {
            None => {
                let left = Duration::from_secs(15).saturating_sub(opened.elapsed());
                if left.is_zero() {
                    return (End::Lost, false);
                }
                timeout = left.as_millis() as u32 + 1;
            }
            // Wait for the UI to react to "connected", so timers are right the first time.
            Some((_, v)) if w.version > *v && sent.as_ref() != Some(&w.activity) => {
                let left = last_send.map_or(Duration::ZERO, |t| MIN_GAP.saturating_sub(t.elapsed()));
                if left.is_zero() {
                    nonce += 1;
                    let a = w.activity.as_ref().map_or(String::new(), |a| format!(",\"activity\":{a}"));
                    let body = format!("{{\"cmd\":\"SET_ACTIVITY\",\"args\":{{\"pid\":{}{a}}},\"nonce\":\"{nonce}\"}}", std::process::id());
                    if !p.write(1, &body) {
                        return fail(&ready, End::Lost);
                    }
                    sent = Some(w.activity);
                    last_send = Some(Instant::now());
                } else {
                    timeout = left.as_millis() as u32 + 1;
                }
            }
            _ => {}
        }
        if !p.begin_read() {
            return fail(&ready, End::Lost);
        }
        let handles = [p.event.0, wake];
        // SAFETY: both handles are valid for the duration of the wait.
        let r = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, timeout) };
        if r == WAIT_FAILED {
            return fail(&ready, End::Lost);
        }
        if r != WAIT_OBJECT_0 {
            continue;
        }
        match p.end_read() {
            Some(b) => inbox.extend_from_slice(b),
            None => return fail(&ready, End::Lost),
        }
        while inbox.len() >= 8 {
            let word = |i: usize| u32::from_le_bytes([inbox[i], inbox[i + 1], inbox[i + 2], inbox[i + 3]]);
            let (op, len) = (word(0), word(4) as usize);
            if len > MAX_FRAME {
                return fail(&ready, End::Lost);
            }
            if inbox.len() < 8 + len {
                break;
            }
            let body: Vec<u8> = inbox[8..8 + len].to_vec();
            inbox.drain(..8 + len);
            let msg = json::parse(&body);
            match op {
                1 => {
                    let Some(m) = msg else { continue };
                    let data = m.get("data");
                    match m.text("evt") {
                        Some("READY") => {
                            let user = data.and_then(|d| d.get("user"));
                            let name = user.and_then(|u| u.text("global_name").or_else(|| u.text("username"))).unwrap_or("Discord");
                            let name: String = name.chars().take(40).collect();
                            ready = Some((name.clone(), want().version));
                            SESSIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            report(Status::Connected(name), None);
                        }
                        Some("ERROR") => {
                            let t = data.and_then(|d| d.text("message")).unwrap_or("Discord rejected this status.");
                            if let Some((n, _)) = &ready {
                                report(Status::Connected(n.clone()), Some(t.chars().take(200).collect()));
                            }
                        }
                        _ if m.text("cmd") == Some("SET_ACTIVITY") => {
                            if let Some((n, _)) = &ready {
                                if status().1.is_some() {
                                    report(Status::Connected(n.clone()), None);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                2 => {
                    let code = msg.as_ref().and_then(|m| m.num("code")).unwrap_or(0.0) as i64;
                    let text = msg.as_ref().and_then(|m| m.text("message")).unwrap_or("");
                    return fail(&ready, match code {
                        4000 => End::Refused("Discord doesn't recognise this Application ID.".into()),
                        4001 | 4003 | 4004 => End::Refused(format!("Discord refused the connection: {}", text.chars().take(120).collect::<String>())),
                        _ => End::Lost,
                    });
                }
                3 => {
                    if !p.write(4, std::str::from_utf8(&body).unwrap_or("{}")) {
                        return fail(&ready, End::Lost);
                    }
                }
                _ => {}
            }
        }
    }
}
