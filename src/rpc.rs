//! The connections to the Discord app on this computer, over its local pipe or socket.
//!
//! Discord shows one status per application, so each status on show at the same time has a line of its
//! own. A line is one thread, asleep unless Discord says something or the status changes, and it only
//! exists once it is needed.
use crate::json::{self, quote};
use crate::pipe::{Got, Pipe, Wake};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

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

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    #[default]
    Off,
    Waiting,
    Connecting,
    Connected(String),
    Failed(String),
}

struct Shared {
    want: Mutex<Want>,
    status: Mutex<(Status, Option<String>)>,
    wake: Wake,
    /// How many times Discord has accepted this line; lets the UI notice quick reconnects.
    sessions: AtomicU32,
}
/// The first line is for the status chosen or in turn, the others for the ones that always show.
pub const LINES: usize = 3;
static SHARED: [OnceLock<Shared>; LINES] = [OnceLock::new(), OnceLock::new(), OnceLock::new()];
static NOTIFY: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
static THREADS: Mutex<Vec<std::thread::JoinHandle<()>>> = Mutex::new(Vec::new());
pub fn sessions(line: usize) -> u32 {
    SHARED[line].get().map_or(0, |s| s.sessions.load(Ordering::Relaxed))
}

/// Who Discord says we are, for the preview.
#[derive(Clone, Default, PartialEq)]
pub struct User { pub id: String, pub name: String, pub username: String, pub avatar: String, pub decoration: String }
static USER: Mutex<Option<User>> = Mutex::new(None);
pub fn user() -> Option<User> {
    USER.lock().ok().and_then(|u| u.clone())
}
impl User {
    /// Address of the ornament around the profile picture.
    pub fn ornament(&self) -> Option<String> {
        let ok = !self.decoration.is_empty() && self.decoration.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        ok.then(|| format!("https://cdn.discordapp.com/avatar-decoration-presets/{}.png?size=160&passthrough=false", self.decoration))
    }
    /// Address of the profile picture, or nothing if Discord sent something odd.
    pub fn picture(&self) -> Option<String> {
        let plain = |s: &str| !s.is_empty() && s.len() < 80 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        (plain(&self.id) && plain(&self.avatar)).then(|| format!("https://cdn.discordapp.com/avatars/{}/{}.png?size=128", self.id, self.avatar))
    }
}

const MAX_FRAME: usize = 1 << 20;
/// Discord accepts about 5 updates per 20 seconds.
const MIN_GAP: Duration = Duration::from_secs(4);

/// `notify` is called from other threads whenever `status` changes.
pub fn start(notify: impl Fn() + Send + Sync + 'static) {
    let _ = NOTIFY.set(Box::new(notify));
    open(0);
}
fn open(line: usize) -> Option<()> {
    NOTIFY.get()?;
    let shared = Shared { want: Mutex::default(), status: Mutex::new((Status::Off, None)), wake: Wake::new()?, sessions: AtomicU32::new(0) };
    SHARED[line].set(shared).ok()?;
    let thread = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || run(line)).ok()?;
    THREADS.lock().ok()?.push(thread);
    Some(())
}

fn update(line: usize, f: impl FnOnce(&mut Want)) {
    if let Some(s) = SHARED[line].get() {
        if let Ok(mut w) = s.want.lock() {
            f(&mut w);
            w.version += 1;
        }
        s.wake.signal();
    }
}
pub fn set(line: usize, app_id: &str, pipe: usize, activity: Option<String>) {
    if SHARED[line].get().is_none() {
        open(line);
    }
    update(line, |w| {
        w.on = true;
        w.app_id = app_id.to_string();
        w.pipe = pipe;
        w.activity = activity;
    });
}
/// Leaves Discord, which takes the status away.
pub fn off(line: usize) {
    update(line, |w| w.on = false);
}
pub fn quit() {
    (0..LINES).for_each(|l| update(l, |w| w.quit = true));
}
/// Waits until every goodbye has gone out.
pub fn join() {
    let threads = THREADS.lock().map(|mut t| std::mem::take(&mut *t)).unwrap_or_default();
    threads.into_iter().for_each(|t| drop(t.join()));
}
/// Connection state, and Discord's complaint about the last update if there was one.
pub fn status(line: usize) -> (Status, Option<String>) {
    SHARED[line].get().and_then(|s| s.status.lock().ok().map(|g| g.clone())).unwrap_or((Status::Off, None))
}

enum End {
    /// Settings changed in a way that needs a new connection (or we were switched off).
    Changed,
    Lost,
    /// Discord refused; retrying the same thing is pointless.
    Refused(String),
}

fn run(line: usize) {
    let (Some(shared), Some(notify)) = (SHARED[line].get(), NOTIFY.get()) else { return };
    let want = || shared.want.lock().map(|g| g.clone()).unwrap_or_default();
    let wake = &shared.wake;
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
    let sleep = |ms: Option<u32>| wake.sleep(ms);
    let mut backoff = 5;
    loop {
        let w = want();
        if w.quit {
            return;
        }
        if !w.on || w.app_id.is_empty() {
            report(Status::Off, None);
            sleep(None);
            continue;
        }
        let Some(mut pipe) = Pipe::open(w.pipe) else {
            // Discord isn't running. Look again every few seconds, slowing down to once a minute.
            report(Status::Waiting, None);
            let until = Instant::now() + Duration::from_secs(backoff);
            backoff = (backoff * 2).min(60);
            wait_until(until, &w, &want, &sleep);
            continue;
        };
        report(Status::Connecting, None);
        let (end, ready) = session(&mut pipe, &w, shared, &want, &report);
        drop(pipe);
        if ready {
            backoff = 5;
        }
        match end {
            End::Changed => {}
            End::Lost => {
                report(Status::Waiting, None);
                wait_until(Instant::now() + Duration::from_secs(backoff), &w, &want, &sleep);
                backoff = (backoff * 2).min(60);
            }
            End::Refused(m) => {
                report(Status::Failed(m), None);
                while !differs(&want(), &w) {
                    sleep(None);
                }
            }
        }
    }
}

fn differs(a: &Want, b: &Want) -> bool {
    a.quit || a.on != b.on || a.app_id != b.app_id || a.pipe != b.pipe
}
/// Sleeps until the time, but returns early if a setting that matters changed.
fn wait_until(t: Instant, w: &Want, want: &dyn Fn() -> Want, sleep: &dyn Fn(Option<u32>)) {
    loop {
        let left = t.saturating_duration_since(Instant::now()).as_millis() as u32;
        if left == 0 || differs(&want(), w) {
            return;
        }
        sleep(Some(left));
    }
}

fn session(p: &mut Pipe, start: &Want, shared: &Shared, want: &dyn Fn() -> Want, report: &dyn Fn(Status, Option<String>)) -> (End, bool) {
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
        let mut timeout = None;
        match &ready {
            None => {
                let left = Duration::from_secs(15).saturating_sub(opened.elapsed());
                if left.is_zero() {
                    return (End::Lost, false);
                }
                timeout = Some(left.as_millis() as u32 + 1);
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
                    timeout = Some(left.as_millis() as u32 + 1);
                }
            }
            _ => {}
        }
        match p.wait(&shared.wake, timeout) {
            Got::Data(b) => inbox.extend_from_slice(b),
            Got::Nothing => continue,
            Got::Closed => return fail(&ready, End::Lost),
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
                            let get = |k: &str| user.and_then(|u| u.text(k)).unwrap_or("").chars().take(80).collect::<String>();
                            if let Ok(mut u) = USER.lock() {
                                *u = Some(User { id: get("id"), name: name.clone(), username: get("username"), avatar: get("avatar"),
                                    decoration: user.and_then(|u| u.get("avatar_decoration_data")).and_then(|d| d.text("asset")).unwrap_or("").chars().take(80).collect() });
                            }
                            ready = Some((name.clone(), want().version));
                            shared.sessions.fetch_add(1, Ordering::Relaxed);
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
                                if shared.status.lock().map_or(false, |g| g.1.is_some()) {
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
