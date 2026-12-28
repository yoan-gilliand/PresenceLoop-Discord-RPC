//! The bridge to Swift: a handful of C functions that exchange text. See `mac/core.h`.
//!
//! Swift sends short commands and reads back one JSON picture of everything it has to draw, so all
//! rules and limits stay in Rust. Strings returned here must be given back to `pl_free`.
use crate::json::quote;
use crate::account;
use crate::lang::{self, tr};
use crate::live;
use crate::model::*;
use crate::state::{St, Tone};
use crate::{rpc, sys, update};
use std::ffi::{c_char, CStr, CString};
use std::sync::Mutex;

static APP: Mutex<Option<St>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut St) -> R) -> Option<R> {
    APP.lock().ok()?.as_mut().map(f)
}
fn give(s: String) -> *mut c_char {
    CString::new(s.replace('\0', "")).map_or(std::ptr::null_mut(), CString::into_raw)
}
/// # Safety
/// `p` must be null or a NUL-terminated string.
unsafe fn take(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
}

/// # Safety
/// `p` must come from one of these functions and not have been freed yet.
#[no_mangle]
pub unsafe extern "C" fn pl_free(p: *mut c_char) {
    if !p.is_null() {
        drop(CString::from_raw(p));
    }
}

/// Loads the settings. False if the file exists but can't be read, in which case nothing may be saved.
/// # Safety
/// `path` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn pl_open(path: *const c_char) -> bool {
    let path = std::path::PathBuf::from(take(path));
    let cfg = match std::fs::read(&path) {
        Ok(b) => read_config(&String::from_utf8_lossy(&b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
        Err(_) => return false,
    };
    lang::choose(cfg.s[S::Lang as usize]);
    if let Ok(mut a) = APP.lock() {
        *a = Some(St::new(path, String::new(), cfg));
    }
    true
}

/// Starts the connection to Discord. `changed` is called from another thread.
#[no_mangle]
pub extern "C" fn pl_start(changed: extern "C" fn()) {
    rpc::start(move || changed());
}

/// Facts about the computer. `battery` is -1 without one; `running` is one name per line.
/// # Safety
/// `running` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn pl_facts(cpu_idle: u64, cpu_total: u64, ram: u32, battery: i32, uptime_s: u64, idle_s: u32, running: *const c_char) {
    let running = take(running).lines().map(|l| l.to_lowercase() + ".exe").collect();
    if let Ok(mut f) = sys::FACTS.lock() {
        *f = sys::Facts { cpu: (cpu_idle, cpu_total), ram, battery: u32::try_from(battery).ok(), uptime_s, idle_s, running };
    }
}

/// Decides what to show. Returns the milliseconds until it should be asked again, or -1 for never.
#[no_mangle]
pub extern "C" fn pl_evaluate() -> i64 {
    with(|s| s.evaluate()).flatten().unwrap_or(-1)
}

/// Runs a command; see the match for the list. Returns text for the few that answer, otherwise null.
/// # Safety
/// `cmd` and `text` must be NUL-terminated strings (`text` may be null).
#[no_mangle]
pub unsafe extern "C" fn pl_do(cmd: *const c_char, a: i64, text: *const c_char) -> *mut c_char {
    let (cmd, text) = (take(cmd), take(text));
    let n = usize::try_from(a).unwrap_or(usize::MAX);
    let mut answer = None;
    with(|s| match cmd.as_str() {
        // The profile being edited: a text field, a choice (index * 100 + value).
        "field" if n < s.draft.f.len() => s.draft.f[n] = text,
        "choice" if n / 100 < 3 && n % 100 < [TYPES.len(), DISPLAYS.len(), TIMES.len()][n / 100] => s.draft.c[n / 100] = n % 100,
        // Settings: text, drop-down (index * 100 + value), switch.
        "global" if n < s.cfg.g.len() => { s.cfg.g[n] = text; s.save() }
        "setting" if n / 100 < S_MAX.len() && n % 100 < S_MAX[n / 100] => {
            s.cfg.s[n / 100] = n % 100;
            lang::choose(s.cfg.s[S::Lang as usize]);
            s.save()
        }
        "switch" => if let Some(t) = [T::Shuffle, T::Startup, T::StartHidden, T::ShowOnLaunch, T::CloseToTray, T::TopMost, T::Updates, T::Pictures].get(n) { s.flip(*t); s.save() }
        "every" => if let Some(t) = parse_span(&text) { s.set_every(t) },
        "everystep" => { let t = step_every(s.rotate_ms() as u64 / 1000, a > 0); s.set_every(t) }
        // The list, by position.
        "select" => s.select_row(n),
        // When it shows: position * 10 + on, in turn or off, in the order of `MODES`.
        "mode" => if let Some(m) = MODES.get(n % 10) { s.set_mode(n / 10, *m) },
        "flip" => s.flip_row(n),
        "only" => s.show_only(n),
        "move" => s.move_row(n / 1000, n % 1000),
        "duplicate" => s.duplicate(),
        "delete" => s.delete(),
        "new" => s.new_profile(),
        "import" => {
            let (name, body) = text.split_once('\n').unwrap_or(("", &text));
            answer = s.import(body, name).then(|| "ok".to_string());
        }
        "export" => {
            let mut out = String::new();
            write_profile(&mut out, &s.draft);
            answer = Some(out);
        }
        "apply" => s.apply(),
        "forget" => { s.cfg.forget_image(&text); s.save() }
        "appname" => if let Some((id, name)) = text.split_once('\n') { s.names.push((id.into(), name.into())) },
        "day" => { let d = live::flip_day(s.draft.t(F::Days), n); s.draft.set(F::Days, &d) }
        "hold" => s.set_hold(a != 0),
        "language" => lang::set_system(&text),
        "save" => s.save(),
        "next" => s.next_profile(),
        "on" => { s.on = a != 0; s.note = None }
        "note" => s.note = Some(text).filter(|t| !t.is_empty()),
        "sample" => s.sample_cpu(),
        "connection" => answer = s.connection_changed().then(|| "new".to_string()),
        "hotkey" => answer = live::parse_hotkey(&text).map(|(m, k)| format!("{m} {k}")),
        "newer" => answer = update::newer(&text).map(|(v, h)| format!("{v} {h}")),
        "quit" => { s.save(); rpc::quit() }
        _ => {}
    });
    answer.map_or(std::ptr::null_mut(), give)
}

/// A text of the interface in the current language.
/// # Safety
/// `text` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn pl_tr(text: *const c_char) -> *mut c_char {
    give(lang::tr(&take(text)).to_string())
}

/// Starts asking for the banner: returns the page to open in the browser, or null.
#[no_mangle]
pub extern "C" fn pl_login() -> *mut c_char {
    let Some((url, l)) = account::begin() else { return std::ptr::null_mut() };
    if let Ok(mut g) = LOGIN.lock() {
        *g = Some(l);
    }
    give(url)
}
/// Blocks until the browser comes back. Returns the body to send for access, or null if the user said no.
#[no_mangle]
pub extern "C" fn pl_login_wait() -> *mut c_char {
    let Some(l) = LOGIN.lock().ok().and_then(|mut g| g.take()) else { return std::ptr::null_mut() };
    account::wait(&l).map_or(std::ptr::null_mut(), |c| give(account::form(&c, &l.verifier)))
}
static LOGIN: Mutex<Option<account::Login>> = Mutex::new(None);
/// What to keep from the profile Discord returned.
/// # Safety
/// `text` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn pl_banner(text: *const c_char) -> *mut c_char {
    give(account::banner(take(text).as_bytes()).unwrap_or_default())
}

/// # Safety
/// `data` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn pl_sha256(data: *const u8, len: usize) -> *mut c_char {
    give(update::sha256(if len == 0 { &[] } else { std::slice::from_raw_parts(data, len) }))
}

/// Writes JSON without having to think about commas.
struct Json(String);
impl Json {
    fn key(&mut self, k: &str) -> &mut Self {
        self.comma();
        quote(&mut self.0, k);
        self.0.push(':');
        self
    }
    fn comma(&mut self) {
        if !self.0.ends_with(['{', '[', ':']) && !self.0.is_empty() {
            self.0.push(',');
        }
    }
    fn s(&mut self, v: &str) {
        self.comma();
        quote(&mut self.0, v);
    }
    fn raw(&mut self, v: impl ToString) {
        self.comma();
        self.0.push_str(&v.to_string());
    }
    fn list<T>(&mut self, v: impl IntoIterator<Item = T>, mut f: impl FnMut(&mut Self, T)) {
        self.comma();
        self.0.push('[');
        for x in v {
            f(self, x);
        }
        self.0.push(']');
    }
    fn obj(&mut self, f: impl FnOnce(&mut Self)) {
        self.comma();
        self.0.push('{');
        f(self);
        self.0.push('}');
    }
}

/// The fixed lists behind menus.
#[no_mangle]
pub extern "C" fn pl_options() -> *mut c_char {
    let mut j = Json(String::new());
    j.obj(|j| {
        let mut texts = |k: &str, v: &[&str]| j.key(k).list(v, |j, t| j.s(t));
        texts("types", &TYPES);
        texts("times", &TIMES);
        texts("themes", &THEMES);
        texts("pipes", &PIPES);
        texts("accents", &ACCENTS.map(|a| a.0));
        texts("tokens", &live::TOKENS.map(|t| t.0));
        texts("tokenHelp", &live::TOKENS.map(|t| t.1));
        texts("languages", &lang::NAMES);
        j.key("accentColours").list(ACCENTS, |j, a| j.raw(a.1));
        j.key("version").s(update::VERSION);
    });
    give(j.0)
}

fn mode_number(mode: Mode) -> usize {
    MODES.iter().position(|m| *m == mode).unwrap_or(2)
}

/// Everything the window and the menu show right now.
#[no_mangle]
pub extern "C" fn pl_snapshot() -> *mut c_char {
    let text = with(|s| {
        let c = s.ctx(s.draft.uid);
        let v = live::build(&s.draft, &c);
        let (line, tone) = s.status_line();
        let mut j = Json(String::new());
        j.obj(|j| {
            j.key("on").raw(s.on);
            j.key("selected").raw(s.index(s.sel));
            j.key("status").s(&line);
            j.key("problems").list(s.problems(&v.warnings), |j, p| j.s(&p));
            j.key("mode").raw(mode_number(s.draft.mode));
            j.key("images").list(&s.cfg.images, |j, i| j.s(i));
            j.key("lines").list(s.draft.lines(), |j, f| j.raw(*f as usize));
            j.key("overview").list(s.overview(), |j, x| j.obj(|j| { j.key("label").s(tr(x.0)); j.key("value").s(&x.1); }));
            j.key("displays").list(s.draft.display_names(), |j, d| j.s(d));
            j.key("timers").list(s.draft.timers(), |j, n| j.raw(n));
            j.key("appName").s(s.app_name());
            j.key("days").list(live::day_set(s.draft.t(F::Days)), |j, d| j.raw(d));
            j.key("mayShow").s(s.may_show_text());
            j.key("memberText").s(&s.member_text(&v));
            j.key("app").s(St::app_id(&s.draft));
            let u = rpc::user().unwrap_or_default();
            j.key("user").s(&u.name);
            j.key("username").s(&u.username);
            j.key("avatar").s(&u.picture().unwrap_or_default());
            j.key("ornament").s(&u.ornament().unwrap_or_default());
            j.key("tone").raw(match tone { Tone::Off => 0, Tone::Good => 1, Tone::Wait => 2, Tone::Bad => 3 });
            j.key("fields").list(&s.draft.f, |j, f| j.s(f));
            j.key("choices").list(s.draft.c, |j, n| j.raw(n));
            j.key("globals").list(&s.cfg.g, |j, g| j.s(g));
            j.key("settings").list(s.cfg.s, |j, n| j.raw(n));
            j.key("switches").list(s.cfg.t, |j, b| j.raw(b));
            j.key("every").s(&show_span(s.rotate_ms() as u64 / 1000));
            // Progress of the current turn, or -1 when the rotation isn't what decides.
            j.key("turn").raw(if s.rotating() { 1.0 - ((s.turn_next - c.now_ms) as f64 / s.rotate_ms() as f64).clamp(0.0, 1.0) } else { -1.0 });
            j.key("rows").list(0..s.cfg.profiles.len(), |j, n| {
                if let Some(r) = s.row(n) {
                    let id = s.cfg.profiles[n].uid;
                    j.obj(|j| {
                        j.key("id").raw(id);
                        j.key("title").s(&r.title);
                        j.key("sub").s(&r.sub);
                        j.key("image").s(&r.image);
                        j.key("app").s(&r.app);
                        j.key("mode").raw(mode_number(r.mode));
                        j.key("live").raw(r.live);
                        j.key("turn").raw(r.turn);
                    });
                }
            });
            j.key("view").obj(|j| {
                j.key("kind").raw(v.kind);
                for (k, t) in [("name", &v.name), ("details", &v.details), ("state", &v.state), ("large", &v.large[0]), ("small", &v.small[0]), ("largeText", &v.large[1])] {
                    j.key(k).s(t);
                }
                j.key("party").s(&v.party.map_or(String::new(), |(a, b)| format!("({a} of {b})")));
                j.key("buttons").list(&v.buttons, |j, b| j.s(&b.0));
                j.key("start").raw(v.start.unwrap_or(0));
                j.key("end").raw(v.end.unwrap_or(0));
                j.key("now").raw(c.now_ms);
            });
        });
        j.0
    });
    text.map_or(std::ptr::null_mut(), give)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;
    use std::io::{Read, Write};
    use std::os::unix::net::UnixListener;

    unsafe fn run(cmd: &str, a: i64, text: &str) -> Option<String> {
        let (c, t) = (CString::new(cmd).unwrap(), CString::new(text).unwrap());
        own(pl_do(c.as_ptr(), a, t.as_ptr()))
    }
    unsafe fn own(p: *mut c_char) -> Option<String> {
        (!p.is_null()).then(|| {
            let s = take(p);
            pl_free(p);
            s
        })
    }
    fn frame(s: &mut impl Read) -> (u32, String) {
        let mut h = [0u8; 8];
        s.read_exact(&mut h).unwrap();
        let mut b = vec![0; u32::from_le_bytes([h[4], h[5], h[6], h[7]]) as usize];
        s.read_exact(&mut b).unwrap();
        (u32::from_le_bytes([h[0], h[1], h[2], h[3]]), String::from_utf8(b).unwrap())
    }

    /// Drives the whole core the way the Mac app does, against a pretend Discord.
    #[test]
    fn whole_app() {
        let dir = std::env::temp_dir().join(format!("presenceloop-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for v in ["XDG_RUNTIME_DIR", "TMPDIR"] {
            std::env::set_var(v, &dir);
        }
        let server = UnixListener::bind(dir.join("discord-ipc-0")).unwrap();
        static TX: Mutex<Option<std::sync::mpsc::Sender<()>>> = Mutex::new(None);
        let (tx, rx) = std::sync::mpsc::channel();
        *TX.lock().unwrap() = Some(tx);
        extern "C" fn changed() {
            let _ = TX.lock().unwrap().as_ref().unwrap().send(());
        }
        let ini = CString::new(dir.join("a.ini").to_str().unwrap()).unwrap();
        unsafe {
            assert!(pl_open(ini.as_ptr()));
            let apps = CString::new("Blender\nFinder").unwrap();
            pl_facts(10, 20, 42, -1, 3600, 0, apps.as_ptr());
            pl_start(changed);
            run("field", F::AppId as i64, "123456789012345678");
            run("field", F::Details as i64, "Hello \"{ram}\"");
            run("apply", 0, "");
            pl_evaluate();
            let (mut c, _) = server.accept().unwrap();
            assert_eq!(frame(&mut c), (0, "{\"v\":1,\"client_id\":\"123456789012345678\"}".into()));
            let hi = br#"{"cmd":"DISPATCH","evt":"READY","data":{"user":{"username":"bob"}}}"#;
            // In pieces, as a socket may deliver it.
            c.write_all(&1u32.to_le_bytes()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(30));
            c.write_all(&(hi.len() as u32).to_le_bytes()).unwrap();
            c.write_all(hi).unwrap();
            loop {
                rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
                if run("connection", 0, "").is_some() {
                    break;
                }
            }
            pl_evaluate();
            let (op, body) = frame(&mut c);
            assert_eq!(op, 1);
            assert!(body.contains(r#""details":"Hello \"42%\"""#), "{body}");

            let snap = || json::parse(own(pl_snapshot()).unwrap().as_bytes()).expect("snapshot is valid JSON");
            let look = |k: &str| snap().text(k).unwrap().to_string();
            let rows = || match snap().get("rows") {
                Some(json::Value::Arr(r)) => r.iter().map(|r| r.text("sub").unwrap().to_string()).collect::<Vec<_>>(),
                _ => panic!("no rows"),
            };
            let j = snap();
            assert_eq!((j.text("status"), j.text("user"), j.text("app")), (Some("Live on Discord"), Some("bob"), Some("123456789012345678")));
            assert_eq!(St::app_id(&Profile::default()), crate::state::BUILT_IN_APP);
            assert!(json::parse(own(pl_options()).unwrap().as_bytes()).is_some());

            // A second status starts switched off. Switched on, it gets a line and an application of its own.
            run("new", 0, "");
            run("field", F::AppId as i64, "");
            run("field", F::Title as i64, "Art");
            run("field", F::Details as i64, "Modelling");
            run("field", F::Programs as i64, "blender.exe");
            run("apply", 0, "");
            pl_evaluate();
            assert_eq!(rows(), ["Live", "Off"]);
            run("flip", 1, "");
            while rx.try_recv().is_ok() {}
            assert!(pl_evaluate() > 0);
            let (mut c2, _) = server.accept().unwrap();
            let (_, hello) = frame(&mut c2);
            assert!(hello.contains("1587235477000556576"), "{hello}");
            c2.write_all(&1u32.to_le_bytes()).unwrap();
            c2.write_all(&(hi.len() as u32).to_le_bytes()).unwrap();
            c2.write_all(hi).unwrap();
            loop {
                rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
                if run("connection", 0, "").is_some() {
                    break;
                }
            }
            pl_evaluate();
            let (_, body) = frame(&mut c2);
            assert!(body.contains("Modelling") && body.contains("\"name\":\"PresenceLoop\u{2060}\""), "{body}");
            assert_eq!(rows(), ["Live", "Live"]);
            assert_eq!(look("memberText"), "Without a custom status: Listening to Modelling");

            // Its rules decide when it may show: hours, days, an app that is open.
            let check = |f: F, v: &str, answer: &str| {
                run("field", f as i64, v);
                run("apply", 0, "");
                pl_evaluate();
                assert_eq!(look("mayShow"), answer, "{v}");
            };
            let (no, yes) = ("Right now: no, it waits.", "Right now: yes, it can show.");
            check(F::Programs, "", "No condition: it can show at any time.");
            check(F::Hours, "25:00-26:00", no);
            assert_eq!(rows(), ["Live", "25:00-26:00"]);
            check(F::Hours, "00:00-24:00", yes);
            check(F::Hours, "", "No condition: it can show at any time.");
            let today = (sys::local_now().wd as i64 + 6) % 7;
            run("day", (today + 1) % 7, "");
            check(F::Hours, "", no);
            run("day", today, "");
            check(F::Hours, "", yes);
            check(F::Days, "", "No condition: it can show at any time.");
            check(F::Programs, "Some App", no);
            check(F::Programs, "Some App, Finder", yes);
            check(F::Programs, "", "No condition: it can show at any time.");

            // Discord shows three at most; the rest waits for room, in the order of the list.
            for _ in 0..2 {
                run("duplicate", 0, "");
            }
            assert_eq!(rows()[2..], ["Off", "Off"]);
            run("flip", 2, "");
            run("flip", 3, "");
            pl_evaluate();
            assert_eq!(rows()[3], "Not showing");
            // Discord shows one "Playing" at a time: the first one on keeps it, the others wait and say why.
            let kind = |k: i64| for n in 0..2 {
                run("select", n, "");
                run("choice", k, "");
                run("apply", 0, "");
            };
            kind(0);
            pl_evaluate();
            assert_eq!(rows()[..2], ["Live", "Not showing"]);
            let why = || matches!(snap().get("problems"), Some(json::Value::Arr(p)) if !p.is_empty());
            assert!(why());
            run("mode", 11, "");
            pl_evaluate();
            assert_eq!(rows()[1], "Not showing");
            run("flip", 0, "");
            pl_evaluate();
            assert!(!why() && rows()[1] != "Not showing", "{:?}", rows());
            run("flip", 0, "");
            run("mode", 10, "");
            kind(1);
            pl_evaluate();
            // Taking turns: one card for all of them, and "next" moves on.
            for n in 1..4 {
                run("mode", n * 10 + 1, "");
            }
            pl_evaluate();
            let turns = |n: usize| rows().iter().position(|r| r == "Next") == Some(n);
            assert!(turns(2), "{:?}", rows());
            run("next", 0, "");
            pl_evaluate();
            assert!(turns(3), "{:?}", rows());
            // Paused, nothing shows; one alone, the others are off.
            run("on", 0, "");
            pl_evaluate();
            assert_eq!((look("status"), rows()[0].clone()), ("Paused".into(), "Paused".into()));
            run("only", 0, "");
            pl_evaluate();
            assert_eq!(rows()[1..], ["Off", "Off", "Off"]);
            // Without turns, "next" hands over to the next in the list.
            run("next", 0, "");
            assert_eq!((rows()[0].as_str(), rows()[1] == "Off"), ("Off", false));
            for _ in 0..2 {
                run("select", 3, "");
                run("delete", 0, "");
            }

            run("select", 0, "");
            run("move", 1000, "");
            assert_eq!(run("import", 0, "x\n<html>"), None);
            assert_eq!(run("import", 0, "Old\n<Preset><Details>a</Details></Preset>").as_deref(), Some("ok"));
            assert_eq!(run("hotkey", 0, "Cmd+Option+K").as_deref(), Some("9 75"));
            let saved = std::fs::read_to_string(dir.join("a.ini")).unwrap();
            assert!(saved.find("title=Art").unwrap() < saved.find("details=Hello").unwrap() && saved.contains("title=Old"));
            // Nonsense must be ignored, not crash.
            for cmd in ["field", "choice", "global", "setting", "switch", "select", "mode", "flip", "only", "move", "zzz"] {
                run(cmd, 99_999, "x");
                run(cmd, -1, "x");
            }
            // Every line says goodbye.
            run("quit", 0, "");
            let mut rest = Vec::new();
            c2.read_to_end(&mut rest).unwrap();
            assert_eq!(&rest[rest.len() - 10..], &[2, 0, 0, 0, 2, 0, 0, 0, b'{', b'}']);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
