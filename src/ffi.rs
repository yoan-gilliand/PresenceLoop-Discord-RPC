//! The bridge to Swift: a handful of C functions that exchange text. See `mac/core.h`.
//!
//! Swift sends short commands and reads back one JSON picture of everything it has to draw, so all
//! rules and limits stay in Rust. Strings returned here must be given back to `pl_free`.
use crate::json::quote;
use crate::account;
use crate::lang;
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
    with(|s| s.tick()).flatten().unwrap_or(-1)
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
        "switch" => if let Some(t) = [T::Rotation, T::Shuffle, T::Startup, T::StartHidden, T::ShowOnLaunch, T::CloseToTray, T::TopMost, T::Updates, T::Pictures].get(n) { s.flip(*t); s.save() }
        "every" => if let Some(t) = parse_span(&text) { s.set_every(t) },
        "everystep" => { let t = step_every(s.rotate_ms() as u64 / 1000, a > 0); s.set_every(t) }
        // The list, by position.
        "select" => s.select_row(n),
        "show" => s.show_row(n),
        "member" => s.toggle_member(n),
        "pin" => s.toggle_pin(n),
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
        "saveshow" => s.save_and_show(),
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
            j.key("active").raw(s.chosen(s.sel));
            j.key("images").list(&s.cfg.images, |j, i| j.s(i));
            j.key("lines").list(s.draft.lines(), |j, f| j.raw(*f as usize));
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
            j.key("canPin").raw(s.can_pin(s.sel));
            j.key("members").raw(s.cfg.profiles.iter().filter(|p| p.rotate && !p.pin).count());
            // Progress of the current turn, or -1 when the rotation isn't what decides.
            j.key("turn").raw(if s.rotating() { 1.0 - ((s.rot_next - c.now_ms) as f64 / s.rotate_ms() as f64).clamp(0.0, 1.0) } else { -1.0 });
            j.key("rows").list(0..s.cfg.profiles.len(), |j, n| {
                if let Some(r) = s.row(n) {
                    let id = s.cfg.profiles[n].uid;
                    j.obj(|j| {
                        j.key("id").raw(id);
                        j.key("title").s(&r.title);
                        j.key("sub").s(&r.sub);
                        j.key("image").s(&r.image);
                        j.key("app").s(&r.app);
                        j.key("showing").raw(r.showing);
                        j.key("member").raw(r.member);
                        j.key("pinned").raw(r.pinned);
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
            run("saveshow", 0, "");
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

            // A rule on an app name, written the Windows way, takes over.
            // A new status carries its own application over; clear it to try the built-in one later.
            run("new", 0, "");
            run("field", F::Title as i64, "Art");
            run("field", F::Details as i64, "Modelling");
            run("field", F::Programs as i64, "blender.exe");
            run("save", 0, "");
            assert!(pl_evaluate() > 0);
            let (_, body) = frame(&mut c);
            assert!(body.contains("Modelling"), "{body}");

            let j = own(pl_snapshot()).unwrap();
            let j = json::parse(j.as_bytes()).expect("snapshot is valid JSON");
            assert_eq!(j.num("selected"), Some(1.0));
            assert_eq!(j.text("status"), Some("Live on Discord"));
            assert_eq!((j.text("user"), j.text("app")), (Some("bob"), Some("123456789012345678")));
            assert_eq!(St::app_id(&Profile::default()), crate::state::BUILT_IN_APP);
            assert!(json::parse(own(pl_options()).unwrap().as_bytes()).is_some());

            // Outside its hours a status is never shown by itself, not even when nothing else is left...
            let look = |k: &str| json::parse(own(pl_snapshot()).unwrap().as_bytes()).unwrap().text(k).unwrap().to_string();
            run("hold", 1, "");
            run("field", F::Programs as i64, "");
            run("field", F::Hours as i64, "25:00-26:00");
            run("apply", 0, "");
            pl_evaluate();
            assert_eq!((look("mayShow"), look("status")), ("Right now: no, it waits.".into(), "Waiting for its app, hours or days".into()));
            // ...unless the user insists, until the rules change.
            run("saveshow", 0, "");
            pl_evaluate();
            assert_eq!(look("status"), "Live on Discord");
            run("field", F::Hours as i64, "25:00-26:00, 26:00-27:00");
            run("apply", 0, "");
            pl_evaluate();
            assert_eq!(look("status"), "Waiting for its app, hours or days");
            run("field", F::Hours as i64, "00:00-24:00");
            run("apply", 0, "");
            pl_evaluate();
            assert_eq!(look("status"), "Live on Discord");
            // Every day but today keeps it hidden; today alone lets it show.
            let today = (sys::local_now().wd as i64 + 6) % 7;
            run("field", F::Hours as i64, "");
            for d in (0..7).filter(|d| *d != today) {
                run("day", d, "");
            }
            run("apply", 0, "");
            pl_evaluate();
            assert_eq!(look("mayShow"), "Right now: no, it waits.");
            run("day", today, "");
            run("apply", 0, "");
            pl_evaluate();
            assert_eq!(look("mayShow"), "No condition: it can show at any time.");
            run("day", (today + 1) % 7, "");
            run("apply", 0, "");
            pl_evaluate();
            assert_eq!((look("mayShow"), look("status")), ("Right now: yes, it can show.".into(), "Live on Discord".into()));
            // An app: closed, then open.
            run("field", F::Programs as i64, "Some App");
            run("apply", 0, "");
            pl_evaluate();
            assert_eq!(look("mayShow"), "Right now: no, it waits.");
            run("field", F::Programs as i64, "Some App, Finder");
            run("apply", 0, "");
            pl_evaluate();
            assert_eq!(look("mayShow"), "Right now: yes, it can show.");
            assert_eq!(look("memberText"), "Without a custom status: Listening to Modelling");

            // Pinned: it moves to a line of its own, with an application of its own, and the other one takes its place.
            let rows = || {
                let j = json::parse(own(pl_snapshot()).unwrap().as_bytes()).unwrap();
                let Some(json::Value::Arr(r)) = j.get("rows") else { panic!("no rows") };
                r.iter().map(|r| r.text("sub").unwrap().to_string()).collect::<Vec<_>>()
            };
            while rx.try_recv().is_ok() {}
            run("field", F::AppId as i64, "");
            run("show", 0, "");
            run("pin", 1, "");
            pl_evaluate();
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
            assert_eq!(rows(), ["Live", "Always live"]);
            // "Show" on it changes nothing, and it never takes a turn.
            run("show", 1, "");
            run("next", 0, "");
            pl_evaluate();
            assert_eq!(rows(), ["Live", "Always live"]);
            // A copy isn't pinned, a second one can be, a third can't.
            run("select", 1, "");
            for _ in 0..2 {
                run("duplicate", 0, "");
            }
            assert!(!rows().contains(&"Always shown".to_string()));
            for n in 0..4 {
                run("pin", n, "");
            }
            let saved = std::fs::read_to_string(dir.join("a.ini")).unwrap();
            assert_eq!(saved.matches("pin=1").count(), 2, "{saved}");
            for n in [0, 2] {
                run("pin", n, "");
            }
            for n in [3, 2] {
                run("select", n, "");
                run("delete", 0, "");
            }
            run("select", 1, "");
            // Unpinned, it leaves politely.
            pl_evaluate();
            let mut rest = Vec::new();
            c2.read_to_end(&mut rest).unwrap();
            assert_eq!(&rest[rest.len() - 10..], &[2, 0, 0, 0, 2, 0, 0, 0, b'{', b'}']);

            run("hold", 0, "");
            run("move", 1000, "");
            run("member", 0, "");
            assert_eq!(run("import", 0, "x\n<html>"), None);
            assert_eq!(run("import", 0, "Old\n<Preset><Details>a</Details></Preset>").as_deref(), Some("ok"));
            assert_eq!(run("hotkey", 0, "Cmd+Option+K").as_deref(), Some("9 75"));
            let saved = std::fs::read_to_string(dir.join("a.ini")).unwrap();
            assert!(saved.find("title=Art").unwrap() < saved.find("details=Hello").unwrap() && saved.contains("title=Old"));
            // Nonsense must be ignored, not crash.
            for cmd in ["field", "choice", "global", "setting", "switch", "select", "show", "member", "move", "zzz"] {
                run(cmd, 99_999, "x");
                run(cmd, -1, "x");
            }
            run("quit", 0, "");
            let mut rest = Vec::new();
            c.read_to_end(&mut rest).unwrap();
            assert_eq!(&rest[rest.len() - 10..rest.len() - 2], &[2, 0, 0, 0, 2, 0, 0, 0]);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
