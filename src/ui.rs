//! The window, the tray icon, and the glue between them and the rest.
//!
//! Rule used throughout: `STATE` is only borrowed for short stretches that make no call which could
//! send a window message, because such a message would re-enter this code.
use crate::gfx::{Canvas, Icon};
use crate::live::{self, Ctx, View};
use crate::model::*;
use crate::rpc::{self, Status};
use crate::sys::{self, wide};
use crate::update;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use windows_sys::core::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// ---------------------------------------------------------------- layout
//
// Every gap and size comes from the Fibonacci sequence: 3 5 8 13 21 34 55 89 144 233 377 610 987.
// The window is 987 x 610 and the sidebar 233. Gaps are 8, 13 or 21; controls are 34 high.

#[derive(Clone, Copy, PartialEq, Debug)]
enum B { Save, New, Insert, Portal, Folder, Import, Settings, Every, Shuffle, Update }

#[derive(Clone, Copy, PartialEq, Debug)]
enum K {
    Label,
    Note,
    Field(F),
    Global(G),
    Choice(C),
    Setting(S),
    Switch(T),
    Power,
    Button(B),
    Tab(u8),
    List,
}

/// `modes`: timer modes this control is for (bit per mode); 0 means always.
struct Def { k: K, pages: u8, modes: u8, x: i32, y: i32, w: i32, h: i32, text: &'static str }

const W: i32 = 987;
const H: i32 = 610;
const SIDE: i32 = 233;
const X0: i32 = SIDE + 21;
const FULL: i32 = 433;
const HALF: i32 = (FULL - 13) / 2;
const X1: i32 = X0 + HALF + 13;
const TOP: i32 = 76;
const ROW: i32 = 21 + 34 + 13;
const ALL: u8 = 0xFF;
/// Pages 0 to 3 are the tabs of a profile; page 4 is the app's own settings.
const TABS: [(&str, i32); 4] = [("Text", 55), ("Images and buttons", 144), ("Timer", 63), ("When to show", 110)];
const SETTINGS: u8 = 4;
const PROFILE_PAGES: u8 = 0b1111;
const PREVIEW: (i32, i32, i32, i32) = (X0 + FULL + 21, 21, 258, 455);
const CARD: (i32, i32, i32, i32) = (13, 440, 207, 102);
const FOOTER: (i32, i32, i32, i32) = (X0, 542, 390, 60);
const FIRST_ID: usize = 100;
// Static-control styles missing from the bindings.
const SS_NOPREFIX: u32 = 0x80;
const SS_ENDELLIPSIS: u32 = 0x4000;

fn defs() -> &'static [Def] {
    static D: OnceLock<Vec<Def>> = OnceLock::new();
    D.get_or_init(|| {
        use K::*;
        let mut v: Vec<Def> = Vec::new();
        let mut one = |k: K, pages: u8, x: i32, y: i32, w: i32, h: i32, text: &'static str| v.push(Def { k, pages, modes: 0, x, y, w, h, text });
        one(List, ALL, 13, 68, 207, 359, "Profiles");
        one(Button(B::New), ALL, 186, 21, 34, 34, "New or import");
        one(Switch(T::Rotation), ALL, 26, 448, 184, 34, "Rotation");
        one(Button(B::Every), ALL, 26, 487, 139, 34, "Time per profile");
        one(Button(B::Shuffle), ALL, 173, 487, 34, 34, "Random order");
        one(Button(B::Settings), ALL, 13, 555, 207, 34, "Settings");
        let mut x = X0;
        for (i, (t, w)) in TABS.iter().enumerate() {
            one(Tab(i as u8), PROFILE_PAGES, x, 21, *w, 34, t);
            x += w + 5;
        }
        // A label with its control under it. `r` is the row.
        let mut row = |page: u8, modes: u8, r: i32, x: i32, w: i32, label: &'static str, k: K, hint: &'static str| {
            let y = TOP + r * ROW;
            v.push(Def { k: Label, pages: 1 << page, modes, x, y, w, h: 21, text: label });
            v.push(Def { k, pages: 1 << page, modes, x, y: y + 21, w, h: 34, text: hint });
        };
        row(0, 0, 0, X0, HALF, "Profile name", Field(F::Title), "Only you see this");
        row(0, 0, 0, X1, HALF, "Discord Application ID", Field(F::AppId), "Numbers only");
        row(0, 0, 1, X0, HALF, "Activity type", Choice(C::Type), "");
        row(0, 0, 1, X1, HALF, "Member list shows", Choice(C::Display), "");
        row(0, 0, 2, X0, FULL, "Activity name", Field(F::Name), "Blank uses your application's name");
        row(0, 0, 3, X0, HALF, "Details", Field(F::Details), "First line");
        row(0, 0, 3, X1, HALF, "Details link", Field(F::DetailsUrl), "Optional web link");
        row(0, 0, 4, X0, HALF, "State", Field(F::State), "Second line");
        row(0, 0, 4, X1, HALF, "State link", Field(F::StateUrl), "Optional web link");
        row(0, 0, 5, X0, HALF, "Party size", Field(F::PartySize), "e.g. 2");
        row(0, 0, 5, X1, HALF, "Party limit", Field(F::PartyMax), "e.g. 5");
        row(1, 0, 0, X0, FULL, "Large image", Field(F::LargeKey), "Uploaded image name, or a web link");
        row(1, 0, 1, X0, HALF, "Text on hover", Field(F::LargeText), "Optional");
        row(1, 0, 1, X1, HALF, "Link when clicked", Field(F::LargeUrl), "Optional web link");
        row(1, 0, 2, X0, FULL, "Small image", Field(F::SmallKey), "Uploaded image name, or a web link");
        row(1, 0, 3, X0, HALF, "Text on hover", Field(F::SmallText), "Optional");
        row(1, 0, 3, X1, HALF, "Link when clicked", Field(F::SmallUrl), "Optional web link");
        row(1, 0, 4, X0, HALF, "Button 1 text", Field(F::B1Text), "Up to 31 characters");
        row(1, 0, 4, X1, HALF, "Button 1 link", Field(F::B1Url), "Web link");
        row(1, 0, 5, X0, HALF, "Button 2 text", Field(F::B2Text), "Up to 31 characters");
        row(1, 0, 5, X1, HALF, "Button 2 link", Field(F::B2Url), "Web link");
        row(2, 0, 0, X0, FULL, "Timer", Choice(C::Time), "");
        row(2, 1 << 5, 1, X0, HALF, "Start", Field(F::Start), "2026-12-31 18:30");
        row(2, 1 << 5, 1, X1, HALF, "End", Field(F::End), "2026-12-31 23:59");
        row(2, 0b1100_0000, 1, X0, HALF, "Minutes", Field(F::Minutes), "e.g. 25");
        row(3, 0, 0, X0, FULL, "While one of these programs is running", Field(F::Programs), "e.g. blender.exe, code.exe");
        row(3, 0, 1, X0, HALF, "At these hours", Field(F::Hours), "e.g. 09:00-17:00");
        row(3, 0, 1, X1, HALF, "On these days", Field(F::Days), "e.g. Mon-Fri");
        row(4, 0, 0, X0, HALF, "Theme", Setting(S::Theme), "");
        row(4, 0, 0, X1, HALF, "Accent colour", Setting(S::Accent), "");
        row(4, 0, 1, X0, HALF, "Interface size", Setting(S::Scale), "");
        row(4, 0, 1, X1, HALF, "Discord app to use", Setting(S::Pipe), "");
        row(4, 0, 2, X0, HALF, "Refresh live text (seconds)", Global(G::RefreshSecs), "30");
        row(4, 0, 2, X1, HALF, "Hide when away (minutes)", Global(G::IdleMinutes), "Blank means never");
        row(4, 0, 3, X0, HALF, "Shortcut: status on / off", Global(G::HotkeyToggle), "e.g. Ctrl+Alt+H");
        row(4, 0, 3, X1, HALF, "Shortcut: next profile", Global(G::HotkeyNext), "e.g. Ctrl+Alt+N");
        let mut some = |k: K, pages: u8, modes: u8, x: i32, y: i32, w: i32, h: i32, text: &'static str| v.push(Def { k, pages, modes, x, y, w, h, text });
        let last = TOP + 6 * ROW;
        some(Button(B::Insert), 0b11, 0, X0, last, HALF, 34, "Insert live text");
        some(Button(B::Portal), 0b01, 0, X1, last, HALF, 34, "Get an Application ID");
        some(Note, 0b10, 0, X1, last, HALF, 34, "Images are uploaded in your Discord application, under Art Assets.");
        some(Note, 0b100, 1 << 5, X0, TOP + 2 * ROW, FULL, 34, "Your local time. Either one can be left blank.");
        some(Note, 0b100, 0b1100_0000, X0, TOP + 2 * ROW, FULL, 34, "Discord shows a progress bar for Listening and Watching.");
        some(Note, 0b1000, 0, X0, TOP + 2 * ROW, FULL, 55, "Shows this profile by itself when everything filled in here is true. If several match, the highest in the list wins.");
        for (i, (t, s)) in [
            (T::Startup, "Start with Windows"), (T::StartHidden, "Start in the tray"), (T::ShowOnLaunch, "Show status on launch"),
            (T::CloseToTray, "Close hides to tray"), (T::TopMost, "Keep window on top"), (T::Updates, "Check for updates"),
        ].iter().enumerate() {
            let i = i as i32;
            some(Switch(*t), 1 << SETTINGS, 0, if i % 2 == 0 { X0 } else { X1 }, TOP + 4 * ROW + i / 2 * 42, HALF + 3, 34, s);
        }
        some(Button(B::Folder), 1 << SETTINGS, 0, X0, last, HALF, 34, "Open settings folder");
        some(Button(B::Import), 1 << SETTINGS, 0, X1, last, HALF, 34, "Import a profile");
        some(Button(B::Update), ALL, 0, X0 + FULL + 21, last, 258, 34, "Update");
        some(Power, ALL, 0, 665, 555, 144, 34, "Show status");
        some(Button(B::Save), ALL, 0, 822, 555, 144, 34, "Save and show");
        v
    })
}
fn find(k: K) -> usize {
    defs().iter().position(|d| d.k == k).unwrap_or(0)
}

// ---------------------------------------------------------------- state

struct St {
    cfg: Config,
    path: PathBuf,
    instance: String,
    /// The profile being edited, and its unsaved copy.
    sel: u32,
    draft: Profile,
    page: u8,
    on: bool,
    /// What the user picked, where the rotation is, and what is actually shown.
    base: u32,
    /// The rule that matches now, and one the user overruled by picking something else.
    rule: Option<u32>,
    overruled: Option<u32>,
    rot: u32,
    rot_next: i64,
    active: Option<u32>,
    away: bool,
    shown_ms: i64,
    started_ms: i64,
    connected_ms: i64,
    sessions: u32,
    status: Status,
    note: Option<String>,
    cpu_prev: (u64, u64),
    cpu_at: i64,
    cpu: u32,
    next_uid: u32,
    /// Newest version the user has been notified about.
    told: String,
    /// Control index of the last text box used, for "Insert live text".
    last_edit: usize,
}

thread_local! {
    static STATE: RefCell<Option<St>> = const { RefCell::new(None) };
    static LOADING: Cell<bool> = const { Cell::new(false) };
    static SCALE: Cell<i32> = const { Cell::new(9600) };
    static DPI: Cell<i32> = const { Cell::new(96) };
    static FONTS: Cell<[isize; 4]> = const { Cell::new([0; 4]) };
    /// The control under the mouse, and in the list: row, zone and an ongoing drag.
    static HOT: Cell<usize> = const { Cell::new(usize::MAX) };
    static ROWHOT: Cell<(i32, Zone)> = const { Cell::new((-1, Zone::None)) };
    static DRAG: Cell<Option<Drag>> = const { Cell::new(None) };
    static LISTPROC: Cell<isize> = const { Cell::new(0) };
    static PAL: Cell<Pal> = const { Cell::new(DARK) };
    static CONTROLS: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
    static MAIN: Cell<HWND> = const { Cell::new(null_mut()) };
    static TASKBAR: Cell<u32> = const { Cell::new(0) };
}

fn st<R>(f: impl FnOnce(&mut St) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}
fn ctl(i: usize) -> HWND {
    CONTROLS.with(|c| c.borrow().get(i).copied().unwrap_or(null_mut()))
}
fn main_wnd() -> HWND {
    MAIN.with(|m| m.get())
}
fn px(v: i32) -> i32 {
    (v * SCALE.with(|s| s.get()) + 4800) / 9600
}
/// One layout unit in pixels, for smooth shapes.
fn unit() -> f32 {
    SCALE.with(|s| s.get()) as f32 / 9600.0
}
fn rc(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT { left: px(x), top: px(y), right: px(x + w), bottom: px(y + h) }
}

impl St {
    fn ctx(&self, uid: u32) -> Ctx {
        let now = sys::now_ms();
        Ctx {
            now_ms: now,
            local: sys::local_now(),
            connected_ms: if matches!(self.status, Status::Connected(_)) { self.connected_ms } else { now },
            started_ms: self.started_ms,
            shown_ms: if self.active == Some(uid) { self.shown_ms } else { now },
            refresh_ms: self.refresh_ms(),
            uptime_s: sys::uptime_s(),
            cpu: self.cpu,
            ram: sys::ram_percent(),
            battery: sys::battery(),
            to_utc: sys::to_utc,
        }
    }
    fn refresh_ms(&self) -> i64 {
        self.cfg.number(G::RefreshSecs, 30, 15, 86_400) as i64 * 1000
    }
    fn rotate_ms(&self) -> i64 {
        self.cfg.number(G::RotateSecs, 60, 15, 86_400) as i64 * 1000
    }
    fn profile(&self, uid: u32) -> Option<&Profile> {
        self.cfg.profiles.iter().find(|p| p.uid == uid)
    }
    fn index(&self, uid: u32) -> usize {
        self.cfg.profiles.iter().position(|p| p.uid == uid).unwrap_or(0)
    }
    fn sample_cpu(&mut self) {
        let now = sys::now_ms();
        if (now - self.cpu_at).abs() < 900 {
            return;
        }
        let t = sys::cpu_times();
        let (idle, total) = (t.0.saturating_sub(self.cpu_prev.0), t.1.saturating_sub(self.cpu_prev.1));
        if total > 0 {
            self.cpu = (100 - (idle * 100 / total).min(100)) as u32;
        }
        self.cpu_prev = t;
        self.cpu_at = now;
    }
    /// Copies the edited profile back and writes the settings file.
    fn save(&mut self) {
        let i = self.index(self.sel);
        self.cfg.profiles[i] = self.draft.clone();
        self.cfg.base = self.index(self.base);
        if let Err(e) = sys::save(&self.path, &write_config(&self.cfg)) {
            self.note = Some(format!("Couldn't save settings: {e}"));
        }
    }
    fn select(&mut self, uid: u32) {
        if let Some(p) = self.profile(uid).cloned() {
            self.sel = uid;
            self.draft = p;
        }
    }
    fn add(&mut self, mut p: Profile, after: usize) -> bool {
        if self.cfg.profiles.len() >= MAX_PROFILES {
            return false;
        }
        p.uid = self.next_uid;
        self.next_uid += 1;
        let uid = p.uid;
        self.cfg.profiles.insert((after + 1).min(self.cfg.profiles.len()), p);
        self.select(uid);
        true
    }
    /// Makes a profile the chosen one right now.
    fn show(&mut self, uid: u32) {
        self.base = uid;
        self.rot = uid;
        self.rot_next = sys::now_ms() + self.rotate_ms();
        self.active = None;
        self.overruled = self.rule;
    }
    fn app_id(p: &Profile) -> &str {
        let id = p.t(F::AppId);
        if (15..=22).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()) { id } else { "" }
    }

    /// Works out what should be shown, tells the connection thread, and returns when to look again.
    fn evaluate(&mut self) -> Option<i64> {
        let now = sys::now_ms();
        let c = &self.cfg;
        let mut wake: Vec<i64> = Vec::new();
        if !self.on {
            self.active = None;
            rpc::set(false, "", 0, None);
            return None;
        }
        self.rule = None;
        if c.profiles.iter().any(|p| p.has_rules()) {
            let need = c.profiles.iter().any(|p| !p.t(F::Programs).is_empty());
            let running = if need { sys::running() } else { Vec::new() };
            self.rule = live::rule_match(c, &running, &sys::local_now());
            wake.push(10_000);
        }
        // A hand-picked profile stays until the situation that triggered the rule changes.
        if self.rule != self.overruled {
            self.overruled = None;
        }
        let mut target = self.rule.filter(|_| self.overruled.is_none());
        if c.on(T::Rotation) && c.profiles.iter().any(|p| p.rotate) {
            if now >= self.rot_next || self.rot_next - now > self.rotate_ms() || self.profile(self.rot).is_none() {
                let shuffle = c.on(T::Shuffle).then(|| (now as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 33);
                self.rot = live::next_in_rotation(c, self.rot, shuffle).unwrap_or(self.base);
                self.rot_next = now + self.rotate_ms();
            }
            target = target.or(Some(self.rot));
            wake.push(self.rot_next - now);
        }
        let target = target.unwrap_or(self.base);
        if self.active != Some(target) {
            self.active = Some(target);
            self.shown_ms = now;
        }
        let away_min = self.cfg.number(G::IdleMinutes, 0, 0, 100_000);
        self.away = away_min > 0 && sys::idle_s() as u64 >= away_min * 60;
        if away_min > 0 {
            wake.push(10_000);
        }
        let Some(p) = self.profile(target).cloned() else { return None };
        if live::is_live(&p) {
            self.sample_cpu();
            let r = self.refresh_ms();
            wake.push(r - now.rem_euclid(r) + 20);
        }
        let v = live::build(&p, &self.ctx(target));
        match p.c[C::Time as usize] {
            4 => {
                let l = sys::local_now();
                wake.push((86_400 - (l.h * 3600 + l.mi * 60 + l.s) as i64) * 1000 + 1000);
            }
            7 => wake.extend(v.end.map(|e| e - now + 50)),
            _ => {}
        }
        rpc::set(true, St::app_id(&p), self.cfg.s[S::Pipe as usize], (!self.away).then(|| v.json()));
        wake.into_iter().min().map(|w| w.clamp(250, 6 * 3_600_000))
    }

    fn status_line(&self) -> (String, u32) {
        let (good, wait, bad) = (0x3BA55D, 0xD9A021, 0xE0525E);
        let shown = self.active.and_then(|u| self.profile(u));
        let grey = PAL.with(|p| p.get()).dim;
        if let Some(n) = &self.note {
            return (n.clone(), bad);
        }
        if !self.on {
            return ("Status is off".into(), grey);
        }
        if shown.map_or(true, |p| St::app_id(p).is_empty()) {
            return match shown {
                Some(p) if !p.t(F::AppId).is_empty() => ("That Application ID doesn't look right. It should be 17 to 20 digits.".into(), bad),
                _ => ("Add a Discord Application ID, then press Save and show".into(), wait),
            };
        }
        match &self.status {
            Status::Off | Status::Connecting => ("Connecting to Discord...".into(), wait),
            Status::Waiting => ("Waiting for Discord to open".into(), wait),
            Status::Failed(e) => (e.clone(), bad),
            Status::Connected(_) if self.away => ("Hidden while you're away".into(), grey),
            Status::Connected(_) if self.active == Some(self.sel) && self.profile(self.sel).map_or(false, |p| *p != self.draft) =>
                ("You have changes that aren't showing yet".into(), wait),
            Status::Connected(u) => (format!("Showing \"{}\" as {u}", shown.map_or("", |p| p.title())), good),
        }
    }
}

// ---------------------------------------------------------------- drawing

#[derive(Clone, Copy)]
struct Pal { bg: u32, side: u32, field: u32, hover: u32, line: u32, text: u32, dim: u32, card: u32, accent: u32, dark: bool }
const DARK: Pal = Pal { bg: 0x1C1D22, side: 0x15161A, field: 0x25272E, hover: 0x30333C, line: 0x3A3D48, text: 0xEEEFF2, dim: 0xA3A7B3, card: 0x202228, accent: 0x3B6FE0, dark: true };
const LIGHT: Pal = Pal { bg: 0xFFFFFF, side: 0xF3F4F7, field: 0xFFFFFF, hover: 0xE9EBF0, line: 0xCBCFD8, text: 0x1B1D22, dim: 0x5A606D, card: 0xFFFFFF, accent: 0x3B6FE0, dark: false };
const GREEN: u32 = 0x3BA55D;
const AMBER: u32 = 0xD9A021;

const BODY: usize = 0;
const BOLD: usize = 1;
const SMALL: usize = 2;
const TITLE: usize = 3;

fn bgr(c: u32) -> COLORREF {
    (c & 0xFF) << 16 | (c & 0xFF00) | c >> 16
}
fn font(i: usize) -> HGDIOBJ {
    FONTS.with(|f| f.get())[i] as HGDIOBJ
}
fn brush(dc: HDC, c: u32) -> HBRUSH {
    // SAFETY: stock DC brush; nothing to free.
    unsafe {
        SetDCBrushColor(dc, bgr(c));
        GetStockObject(DC_BRUSH) as HBRUSH
    }
}
fn measure(dc: HDC, s: &str, r: RECT, f: usize, flags: u32) -> (i32, i32) {
    let mut m = r;
    let t: Vec<u16> = s.encode_utf16().collect();
    // SAFETY: length is passed explicitly; `m` is a live rect.
    unsafe {
        let old = SelectObject(dc, font(f));
        DrawTextW(dc, t.as_ptr(), t.len() as i32, &mut m, flags | DT_NOPREFIX | DT_CALCRECT);
        SelectObject(dc, old);
    }
    (m.right - m.left, m.bottom - m.top)
}
fn text(dc: HDC, s: &str, r: RECT, f: usize, c: u32, flags: u32) {
    let mut r = r;
    let t: Vec<u16> = s.encode_utf16().collect();
    // SAFETY: as above.
    unsafe {
        let old = SelectObject(dc, font(f));
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, bgr(c));
        DrawTextW(dc, t.as_ptr(), t.len() as i32, &mut r, flags | DT_NOPREFIX | DT_END_ELLIPSIS);
        SelectObject(dc, old);
    }
}
const LINE: u32 = DT_SINGLELINE | DT_VCENTER;

fn clock(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// The card on the right: roughly what other people will see.
fn draw_preview(c: &mut Canvas, v: &View, p: &Pal, now: i64) {
    let (x, y, w, _) = PREVIEW;
    let u = unit();
    text(c.dc, "Preview", rc(x, y, w, 34), BOLD, p.text, LINE);
    let shown_name = if v.name.is_empty() { "Your application's name" } else { &v.name };
    let has_time = v.start.is_some() || v.end.is_some();
    let bar = v.start.is_some() && v.end.is_some() && (v.kind == 1 || v.kind == 2);
    let lines = 1 + !v.details.is_empty() as i32 + !v.state.is_empty() as i32 + has_time as i32;
    let body = (lines * 21).max(55) + if bar { 8 } else { 0 };
    let h = 13 + 21 + 8 + body + v.buttons.len() as i32 * 42 + 13;
    c.boxed(rc(x, TOP, w, h), 13.0 * u, p.card, p.line, u.max(1.0));
    let head = if v.kind == 0 { "Playing".to_string() } else { format!("{} {shown_name}", TYPES[v.kind.min(3)]) };
    text(c.dc, &head, rc(x + 13, TOP + 13, w - 26, 21), SMALL, p.dim, LINE);
    let iy = TOP + 42;
    c.round(rc(x + 13, iy, 55, 55), 8.0 * u, p.hover);
    let short = |k: &str| k.rsplit('/').next().unwrap_or(k).split('?').next().unwrap_or("").to_string();
    let label = if v.large[0].is_empty() { "Image".into() } else { short(&v.large[0]) };
    text(c.dc, &label, rc(x + 16, iy, 49, 55), SMALL, p.dim, LINE | DT_CENTER);
    if !v.small[0].is_empty() && !v.large[0].is_empty() {
        let (dx, dy) = ((x + 63) as f32 * u, (iy + 50) as f32 * u);
        c.dot(dx, dy, 11.0 * u, p.card);
        c.dot(dx, dy, 8.0 * u, p.accent);
    }
    let (tx, tw) = (x + 81, w - 94);
    let mut ty = iy;
    text(c.dc, shown_name, rc(tx, ty, tw, 21), BOLD, p.text, LINE);
    ty += 21;
    if !v.details.is_empty() {
        text(c.dc, &v.details, rc(tx, ty, tw, 21), BODY, p.text, LINE);
        ty += 21;
    }
    if !v.state.is_empty() {
        let s = v.party.map_or(v.state.clone(), |(a, b)| format!("{} ({a} of {b})", v.state));
        text(c.dc, &s, rc(tx, ty, tw, 21), BODY, p.text, LINE);
        ty += 21;
    }
    match (v.start, v.end) {
        (Some(a), Some(b)) if bar => {
            let len = (b - a).max(1);
            let done = (now - a).clamp(0, len);
            text(c.dc, &format!("{} / {}", clock(done), clock(len)), rc(tx, ty, tw, 21), SMALL, p.dim, LINE);
            let r = rc(tx, ty + 23, tw, 3);
            c.round(r, 2.0 * u, p.line);
            c.round(RECT { right: r.left + ((r.right - r.left) as i64 * done / len) as i32, ..r }, 2.0 * u, p.accent);
        }
        (_, Some(b)) => text(c.dc, &format!("{} left", clock(b - now)), rc(tx, ty, tw, 21), SMALL, p.dim, LINE),
        (Some(a), None) => text(c.dc, &format!("{} elapsed", clock(now - a)), rc(tx, ty, tw, 21), SMALL, p.dim, LINE),
        _ => {}
    }
    let mut by = iy + body + 8;
    for (l, _) in &v.buttons {
        let r = rc(x + 13, by, w - 26, 34);
        c.round(r, 5.0 * u, p.hover);
        text(c.dc, l, r, BODY, p.text, LINE | DT_CENTER);
        by += 42;
    }
    let limit = px(PREVIEW.1 + PREVIEW.3);
    let mut ny = px(TOP + h + 21);
    for m in &v.warnings {
        let r = RECT { left: px(x + 13), right: px(x + w), top: ny, bottom: limit };
        let mh = measure(c.dc, m, r, SMALL, DT_WORDBREAK).1;
        if ny + mh > limit {
            break;
        }
        c.round(RECT { left: px(x), right: px(x + 3), top: ny, bottom: ny + mh }, 2.0 * u, AMBER);
        text(c.dc, m, r, SMALL, p.text, DT_WORDBREAK);
        ny += mh + px(8);
    }
}

fn paint(h: HWND) {
    // SAFETY: no arguments.
    let focus = unsafe { GetFocus() };
    let p = PAL.with(|p| p.get());
    let Some((view, now, mut line, page, mode, turn)) = st(|s| {
        let c = s.ctx(s.draft.uid);
        // How far the current turn in the rotation has got, from 0 to 1.
        let turn = (s.rotating()).then(|| 1.0 - ((s.rot_next - c.now_ms) as f32 / s.rotate_ms() as f32).clamp(0.0, 1.0));
        (live::build(&s.draft, &c), c.now_ms, s.status_line(), s.page, s.draft.c[2], turn)
    }) else {
        // SAFETY: tells Windows the area is handled, so it doesn't ask again in a loop.
        unsafe { ValidateRect(h, null()) };
        return;
    };
    if let Some(t) = hint() {
        line = (t.into(), p.dim);
    }
    // SAFETY: normal WM_PAINT.
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let screen = BeginPaint(h, &mut ps);
        if let Some(mut c) = Canvas::new(screen, ps.rcPaint) {
            let u = unit();
            c.fill(rc(0, 0, W + 50, H + 50), p.bg);
            c.fill(rc(0, 0, SIDE, H + 50), p.side);
            text(c.dc, "Profiles", rc(21, 21, 150, 34), TITLE, p.text, LINE);
            let (x, y, w, ch) = CARD;
            c.boxed(rc(x, y, w, ch), 8.0 * u, p.card, p.line, u.max(1.0));
            if let Some(t) = turn {
                let r = rc(x + 13, y + ch - 13, w - 26, 3);
                c.round(r, 2.0 * u, p.line);
                c.round(RECT { right: r.left + ((r.right - r.left) as f32 * t) as i32, ..r }, 2.0 * u, p.accent);
            }
            if page == SETTINGS {
                text(c.dc, "Settings", rc(X0, 21, 144, 34), TITLE, p.text, LINE);
                let state = match update::state() {
                    update::State::Current => ", up to date",
                    update::State::Failed(_) => ", couldn't check for updates",
                    _ => "",
                };
                text(c.dc, &format!("Version {}{state}", update::VERSION), rc(X0 + 144, 21, FULL - 144, 34), SMALL, p.dim, LINE | DT_RIGHT);
            }
            for (i, d) in defs().iter().enumerate() {
                if visible(d, page, mode) && matches!(d.k, K::Field(_) | K::Global(_)) {
                    let on = ctl(i) == focus;
                    let edge = if on { p.accent } else { p.line };
                    c.boxed(rc(d.x, d.y, d.w, d.h), 5.0 * u, p.field, edge, if on { 1.6 * u } else { u.max(1.0) });
                }
            }
            let (x, y, fw, fh) = FOOTER;
            c.dot((x + 5) as f32 * u, (y + 30) as f32 * u, 5.0 * u, line.1);
            let area = rc(x + 18, y, fw - 18, fh);
            let th = measure(c.dc, &line.0, area, BODY, DT_WORDBREAK).1;
            let pad = ((area.bottom - area.top) - th).max(0) / 2;
            text(c.dc, &line.0, RECT { top: area.top + pad, ..area }, BODY, p.text, DT_WORDBREAK);
            draw_preview(&mut c, &view, &p, now);
            c.show();
        }
        EndPaint(h, &ps);
    }
}

fn choice_text(s: &St, k: K) -> &'static str {
    match k {
        K::Choice(C::Type) => TYPES[s.draft.c[0]],
        K::Choice(C::Display) => DISPLAYS[s.draft.c[1]],
        K::Choice(C::Time) => TIMES[s.draft.c[2]],
        K::Setting(x) => options(x)[s.cfg.s[x as usize]],
        _ => "",
    }
}
fn options(x: S) -> Vec<&'static str> {
    match x {
        S::Theme => THEMES.to_vec(),
        S::Accent => ACCENTS.iter().map(|a| a.0).collect(),
        S::Scale => SCALES.iter().map(|a| a.0).collect(),
        S::Pipe => PIPES.to_vec(),
    }
}

fn draw_switch(c: &mut Canvas, right: i32, mid: i32, on: bool, p: &Pal) {
    let u = unit();
    let r = RECT { left: right - px(34), right, top: mid - px(10), bottom: mid - px(10) + px(20) };
    c.round(r, 10.0 * u, if on { p.accent } else if p.dark { 0x545866 } else { 0xA4A9B6 });
    let cy = (r.top + r.bottom) as f32 / 2.0;
    c.dot(if on { r.right as f32 - 10.0 * u } else { r.left as f32 + 10.0 * u }, cy, 7.0 * u, 0xFFFFFF);
}

fn draw_row(c: &mut Canvas, r: RECT, n: usize, selected: bool, focused: bool, p: &Pal) {
    c.fill(r, p.side);
    let u = unit();
    let Some(Some(row)) = st(|s| s.row(n)) else { return };
    let (hot, zone) = ROWHOT.with(|h| h.get());
    let hot = hot == n as i32;
    let drag = DRAG.with(|d| d.get()).filter(|d| d.on);
    let area = RECT { bottom: r.bottom - px(3), ..r };
    let mid = (area.top + area.bottom) / 2;
    let back = if selected || hot && drag.is_none() { p.hover } else { p.side };
    if back != p.side {
        c.boxed(area, 8.0 * u, back, if focused { p.accent } else { back }, 1.6 * u);
    }
    let (px0, cy) = (r.left as f32 + 21.0 * u, mid as f32);
    let on_play = hot && zone == Zone::Play;
    if hot && drag.is_none() && !(row.showing && !on_play) {
        c.dot(px0, cy, 13.0 * u, if on_play { p.accent } else { p.line });
        c.icon(Icon::Play, px0, cy, u * 0.8, if on_play { 0xFFFFFF } else { p.text });
    } else if row.showing {
        c.dot(px0, cy, 5.0 * u, GREEN);
    } else {
        c.dot(px0, cy, 3.0 * u, if p.dark { 0x646875 } else { 0xA4A9B6 });
    }
    // Rotation mark: always there for members, offered on hover for the others.
    let lx = r.right as f32 - 21.0 * u;
    let on_loop = hot && zone == Zone::Loop;
    if on_loop {
        c.dot(lx, cy, 13.0 * u, p.line);
    }
    if row.member || hot || selected {
        let off = if p.dark { 0x646875 } else { 0xA4A9B6 };
        c.icon(Icon::Loop, lx, cy, u * 0.9, if row.member { if row.rotation { if p.dark { lighten(p.accent) } else { p.accent } } else { p.dim } } else { off });
    }
    let t = RECT { left: r.left + px(42), right: r.right - px(39), top: mid - px(21), bottom: mid };
    text(c.dc, &row.title, t, if selected { BOLD } else { BODY }, p.text, DT_SINGLELINE | DT_BOTTOM);
    let t = RECT { top: mid + px(2), bottom: mid + px(20), ..t };
    text(c.dc, &row.sub, t, SMALL, if row.showing { if p.dark { 0x63C985 } else { 0x23783F } } else { p.dim }, DT_SINGLELINE);
    if let Some(d) = drag {
        let y = if d.to == n { Some(r.top) } else if d.to == n + 1 && row.last { Some(r.bottom - px(3)) } else { None };
        if let Some(y) = y {
            c.round(RECT { left: r.left + px(5), right: r.right - px(5), top: y, bottom: y + px(3) }, 2.0 * u, p.accent);
        }
    }
}
/// Accent colours are chosen for white text; on dark backgrounds, icons need a brighter version.
fn lighten(c: u32) -> u32 {
    let f = |s: u32| ((c >> s & 255) + (255 - (c >> s & 255)) * 2 / 5) << s;
    f(16) | f(8) | f(0)
}

fn draw_item(d: &DRAWITEMSTRUCT) {
    let i = (d.CtlID as usize).wrapping_sub(FIRST_ID);
    let Some(def) = defs().get(i) else { return };
    let p = PAL.with(|p| p.get());
    let r = d.rcItem;
    let Some(mut cv) = Canvas::new(d.hDC, r) else { return };
    let c = &mut cv;
    let u = unit();
    let hot = HOT.with(|h| h.get()) == i;
    let focused = d.itemState & ODS_FOCUS != 0 && d.itemState & 0x200 == 0; // 0x200: keyboard cues hidden
    let down = d.itemState & ODS_SELECTED != 0;
    let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
    let mid = (r.top + r.bottom) / 2;
    let behind = match def.k {
        K::Switch(T::Rotation) | K::Button(B::Every | B::Shuffle) => p.card,
        K::List | K::Button(B::New | B::Settings) => p.side,
        _ => p.bg,
    };
    let idle = if hot || down { p.hover } else { p.field };
    c.fill(r, behind);
    let dropdown = |c: &mut Canvas, t: &str, left: i32| {
        c.boxed(r, 5.0 * u, idle, if focused { p.accent } else { p.line }, if focused { 1.6 * u } else { u.max(1.0) });
        text(c.dc, t, RECT { left: r.left + px(left), right: r.right - px(26), ..r }, BODY, p.text, LINE);
        c.icon(Icon::Down, r.right as f32 - 16.0 * u, cy, u, p.dim);
    };
    match def.k {
        K::List => draw_row(c, r, d.itemID as usize, down, d.itemState & ODS_FOCUS != 0, &p),
        K::Tab(n) => {
            let sel = st(|s| s.page == n).unwrap_or(false);
            let f = if sel { BOLD } else { BODY };
            text(c.dc, def.text, r, f, if sel || hot { p.text } else { p.dim }, LINE);
            if sel || focused {
                let w = measure(c.dc, def.text, r, f, DT_SINGLELINE).0;
                c.round(RECT { right: r.left + w, top: r.bottom - px(3), ..r }, 2.0 * u, if sel { p.accent } else { p.line });
            }
        }
        K::Switch(_) | K::Power => {
            let (on, label) = st(|s| match def.k {
                K::Switch(T::Rotation) => {
                    let n = s.cfg.profiles.iter().filter(|q| q.rotate).count();
                    (s.cfg.on(T::Rotation), if n > 0 { format!("Rotation ({n})") } else { "Rotation".into() })
                }
                K::Switch(t) => (s.cfg.on(t), def.text.to_string()),
                _ => (s.on, def.text.to_string()),
            }).unwrap_or_default();
            let bold = matches!(def.k, K::Switch(T::Rotation));
            let pad = if def.k == K::Power { 13 } else { 0 };
            // The switch stops 3 units short of the edge, leaving room for the focus ring.
            text(c.dc, &label, RECT { left: r.left + px(pad), right: r.right - px(42), ..r }, if bold { BOLD } else { BODY }, p.text, LINE);
            let right = r.right - px(3);
            if focused {
                let ring = RECT { left: right - px(37), right: (right + px(3)).min(r.right), top: mid - px(13), bottom: mid + px(13) };
                c.boxed(ring, 13.0 * u, behind, p.text, 1.6 * u);
            }
            draw_switch(c, right, mid, on, &p);
        }
        K::Choice(_) | K::Setting(_) => {
            let t = st(|s| choice_text(s, def.k)).unwrap_or("");
            let accent = def.k == K::Setting(S::Accent);
            dropdown(c, t, if accent { 34 } else { 13 });
            if accent {
                c.dot(r.left as f32 + 21.0 * u, cy, 6.5 * u, p.accent);
            }
        }
        K::Button(B::Every) => {
            let t = st(|s| {
                let n = s.rotate_ms() as u64 / 1000;
                EVERY.iter().find(|e| e.0 == n).map_or(format!("Every {n} s"), |e| e.1.to_string())
            }).unwrap_or_default();
            dropdown(c, &t, 13);
        }
        K::Button(b @ (B::New | B::Shuffle)) => {
            let on = b == B::Shuffle && st(|s| s.cfg.on(T::Shuffle)).unwrap_or(false);
            let inside = if on { p.accent } else if b == B::New && !hot { p.side } else { idle };
            c.boxed(r, 5.0 * u, inside, if focused { p.text } else if on { p.accent } else { p.line }, u.max(1.0));
            c.icon(if b == B::New { Icon::Plus } else { Icon::Shuffle }, cx, cy, u, if on { 0xFFFFFF } else { p.text });
        }
        K::Button(B::Settings) => {
            let on = st(|s| s.page == SETTINGS).unwrap_or(false);
            let inside = if on || hot { p.hover } else { p.side };
            c.boxed(r, 5.0 * u, inside, if focused { p.accent } else { inside }, 1.6 * u);
            c.icon(Icon::Gear, r.left as f32 + 21.0 * u, cy, u, p.dim);
            text(c.dc, def.text, RECT { left: r.left + px(42), ..r }, if on { BOLD } else { BODY }, p.text, LINE);
        }
        K::Button(b) => {
            let main = matches!(b, B::Save | B::Update);
            let label = if b == B::Update { update_label().unwrap_or_default() } else { def.text.to_string() };
            let (inside, edge, ink) = if main {
                let a = if hot || down { shade(p.accent) } else { p.accent };
                (a, a, 0xFFFFFF)
            } else {
                (idle, p.line, p.text)
            };
            c.boxed(r, 5.0 * u, inside, if focused { p.text } else { edge }, u.max(1.0));
            text(c.dc, &label, r, if main { BOLD } else { BODY }, ink, LINE | DT_CENTER);
        }
        _ => {}
    }
    c.show();
}
fn shade(c: u32) -> u32 {
    let f = |s: u32| ((c >> s & 255) * 7 / 8) << s;
    f(16) | f(8) | f(0)
}

// ---------------------------------------------------------------- the profile list

#[derive(Clone, Copy, PartialEq)]
enum Zone { None, Play, Body, Loop }
#[derive(Clone, Copy)]
struct Drag { from: usize, y: i32, on: bool, to: usize }

struct Row { title: String, sub: String, showing: bool, member: bool, rotation: bool, last: bool }

impl St {
    /// Is the rotation what decides the current status?
    fn rotating(&self) -> bool {
        self.on && self.cfg.on(T::Rotation) && self.active == Some(self.rot) && (self.rule.is_none() || self.overruled.is_some())
            && self.cfg.profiles.iter().any(|p| p.rotate && p.uid != self.rot)
    }
    fn row(&self, n: usize) -> Option<Row> {
        let p = self.cfg.profiles.get(n)?;
        let p = if p.uid == self.sel { &self.draft } else { p };
        let showing = self.active == Some(p.uid) && !self.away && matches!(self.status, Status::Connected(_));
        let next = self.rotating() && !self.cfg.on(T::Shuffle) && live::next_in_rotation(&self.cfg, self.rot, None) == Some(p.uid);
        let sub = if showing && self.rotating() {
            format!("Showing, {} left", clock(self.rot_next - sys::now_ms() + 999))
        } else if showing {
            if self.rule == Some(p.uid) { "Showing by its rule".into() } else { "Showing now".into() }
        } else if next {
            "Up next".into()
        } else if !p.t(F::Programs).is_empty() {
            format!("With {}", p.t(F::Programs))
        } else if p.has_rules() {
            format!("{} {}", p.t(F::Days), p.t(F::Hours)).trim().to_string()
        } else if !p.t(F::Details).is_empty() {
            p.t(F::Details).into()
        } else {
            "Empty".into()
        };
        Some(Row { title: p.title().into(), sub, showing, member: p.rotate, rotation: self.cfg.on(T::Rotation), last: n + 1 == self.cfg.profiles.len() })
    }
}

/// What the mouse is over, explained in the status line. Replaces pop-up tooltips.
fn hint() -> Option<&'static str> {
    if DRAG.with(|d| d.get()).map_or(false, |d| d.on) {
        return Some("Drop it where you want it in the list");
    }
    let (n, zone) = ROWHOT.with(|h| h.get());
    if n >= 0 {
        let member = st(|s| s.cfg.profiles.get(n as usize).map_or(false, |p| p.rotate)).unwrap_or(false);
        return match zone {
            Zone::Play => Some("Show this profile now"),
            Zone::Loop if member => Some("In the rotation. Click to take it out"),
            Zone::Loop => Some("Click to add it to the rotation"),
            Zone::Body => Some("Click to edit, double-click to show, drag to move, right-click for more"),
            Zone::None => None,
        };
    }
    match defs().get(HOT.with(|h| h.get()))?.k {
        K::Button(B::New) => Some("New profile, or import one"),
        K::Button(B::Shuffle) => Some("Rotate in random order"),
        K::Button(B::Every) => Some("How long each profile stays up"),
        K::Switch(T::Rotation) => Some("Take turns showing the profiles marked with arrows"),
        _ => None,
    }
}
fn redraw_list() {
    // SAFETY: our own child window.
    unsafe { InvalidateRect(ctl(find(K::List)), null(), 0) };
    invalidate(Some(rc(FOOTER.0, FOOTER.1, FOOTER.2, FOOTER.3)));
}
fn set_rowhot(v: (i32, Zone)) {
    if ROWHOT.with(|h| h.replace(v)) != v {
        redraw_list();
    }
}

fn select_row(n: usize) {
    let left_settings = st(|s| {
        s.save();
        if let Some(u) = s.cfg.profiles.get(n).map(|p| p.uid) {
            s.select(u);
        }
        s.page == SETTINGS
    }).unwrap_or(false);
    load_controls();
    evaluate();
    if left_settings {
        show_page(0);
    }
}
fn show_row(n: usize) {
    st(|s| {
        s.save();
        if let Some(u) = s.cfg.profiles.get(n).map(|p| p.uid) {
            s.on = true;
            s.note = None;
            s.show(u);
            s.save();
        }
    });
    evaluate();
}
fn toggle_member(n: usize) {
    st(|s| {
        if let Some(p) = s.cfg.profiles.get_mut(n) {
            p.rotate = !p.rotate;
            if p.uid == s.sel {
                s.draft.rotate = p.rotate;
            }
        }
        s.save();
    });
    evaluate();
    redraw_controls();
}
/// Moves a profile so that it ends up before the one now at `to`.
fn move_row(from: usize, to: usize) {
    st(|s| {
        s.save();
        let to = if to > from { to - 1 } else { to };
        if from < s.cfg.profiles.len() && to < s.cfg.profiles.len() {
            let p = s.cfg.profiles.remove(from);
            s.cfg.profiles.insert(to, p);
        }
        s.save();
    });
    load_controls();
}
fn duplicate() {
    st(|s| {
        s.save();
        let mut p = s.draft.clone();
        p.set(F::Title, &format!("{} copy", s.draft.title()));
        let i = s.index(s.sel);
        s.add(p, i);
        s.save();
    });
    load_controls();
}
fn delete_selected() {
    let Some((i, n, title)) = st(|s| (s.index(s.sel), s.cfg.profiles.len(), s.draft.title().to_string())) else { return };
    if n < 2 {
        message("This is your only profile, so it can't be deleted. Add another one first.", MB_ICONINFORMATION);
        return;
    }
    if message(&format!("Delete \"{title}\"? This can't be undone."), MB_ICONWARNING | MB_OKCANCEL | MB_DEFBUTTON2) != IDOK {
        return;
    }
    st(|s| {
        let gone = s.sel;
        s.cfg.profiles.remove(i);
        let next = s.cfg.profiles[i.min(s.cfg.profiles.len() - 1)].uid;
        if s.base == gone {
            s.base = next;
        }
        s.select(next);
        s.save();
    });
    load_controls();
    evaluate();
}
fn rename() {
    show_page(0);
    let e = ctl(find(K::Field(F::Title)));
    // SAFETY: our own text box.
    unsafe {
        SetFocus(e);
        SendMessageW(e, EM_SETSEL, 0, -1);
    }
}
fn new_profile() {
    st(|s| {
        s.save();
        let mut p = Config::default().profiles.remove(0);
        p.set(F::Title, "New profile");
        p.set(F::AppId, &s.draft.f[F::AppId as usize].clone());
        let i = s.index(s.sel);
        s.add(p, i);
        s.save();
    });
    load_controls();
    evaluate();
    rename();
}
fn add_menu(at: Option<HWND>) {
    match menu(&[item("New profile", 1), item("Import a profile or CustomRP preset...", 2)], at) {
        Some(1) => new_profile(),
        Some(2) => import_dialog(),
        _ => {}
    }
}
fn import_dialog() {
    if let Some(p) = file_dialog(false, "") {
        import(&p);
    }
}
fn row_menu(at: Option<HWND>) {
    let Some((i, n, member, title)) = st(|s| (s.index(s.sel), s.cfg.profiles.len(), s.draft.rotate, s.draft.title().to_string())) else { return };
    let mut items = vec![item("Show now\tDouble-click", 1), Item { checked: member, ..item("In the rotation", 2) }, item("", 0), item("Rename\tF2", 3),
        item("Duplicate\tCtrl+D", 4), item("Move up\tAlt+Up", 5), item("Move down\tAlt+Down", 6), item("Export...", 7), item("", 0), item("Delete\tDel", 8)];
    items[5].off = i == 0;
    items[6].off = i + 1 >= n;
    items[9].off = n < 2;
    match menu(&items, at) {
        Some(1) => show_row(i),
        Some(2) => toggle_member(i),
        Some(3) => rename(),
        Some(4) => duplicate(),
        Some(5) => move_row(i, i - 1),
        Some(6) => move_row(i, i + 2),
        Some(7) => {
            if let Some(p) = file_dialog(true, &title) {
                let mut out = String::new();
                st(|s| write_profile(&mut out, &s.draft));
                if let Err(e) = std::fs::write(&p, out) {
                    message(&format!("Couldn't export the profile: {e}"), MB_ICONWARNING);
                }
            }
        }
        Some(8) => delete_selected(),
        _ => {}
    }
}

/// Mouse and keyboard handling added on top of the standard list box, which still provides
/// scrolling, arrow keys and screen reader support.
unsafe extern "system" fn listproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let next = || {
        let f: WNDPROC = std::mem::transmute(LISTPROC.with(|p| p.get()));
        CallWindowProcW(f, h, msg, wp, lp)
    };
    let (x, y) = ((lp & 0xFFFF) as u16 as i16 as i32, (lp >> 16 & 0xFFFF) as u16 as i16 as i32);
    let count = || SendMessageW(h, LB_GETCOUNT, 0, 0).max(0) as i32;
    let row_h = || (SendMessageW(h, LB_GETITEMHEIGHT, 0, 0) as i32).max(1);
    let top = || SendMessageW(h, LB_GETTOPINDEX, 0, 0) as i32;
    let hit = || {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        let n = top() + y.div_euclid(row_h());
        if y < 0 || y >= r.bottom || x < 0 || x >= r.right || n >= count() {
            return (-1, Zone::None);
        }
        (n, if x < px(39) { Zone::Play } else if x >= r.right - px(39) { Zone::Loop } else { Zone::Body })
    };
    match msg {
        WM_ERASEBKGND => {
            // Only the part below the last row; rows paint themselves.
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(h, &mut r);
            r.top = ((count() - top()) * row_h()).min(r.bottom);
            FillRect(wp as HDC, &r, brush(wp as HDC, PAL.with(|p| p.get()).side));
            return 1;
        }
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
            if let Some(mut d) = DRAG.with(|d| d.get()) {
                if !d.on && (y - d.y).abs() > px(5) {
                    d.on = true;
                }
                if d.on {
                    let mut r: RECT = std::mem::zeroed();
                    GetClientRect(h, &mut r);
                    if y < 0 {
                        SendMessageW(h, LB_SETTOPINDEX, (top() - 1).max(0) as usize, 0);
                    } else if y > r.bottom {
                        SendMessageW(h, LB_SETTOPINDEX, (top() + 1) as usize, 0);
                    }
                    d.to = (top() + (y + row_h() / 2).div_euclid(row_h())).clamp(0, count()) as usize;
                }
                DRAG.with(|c| c.set(Some(d)));
                redraw_list();
                return 0;
            }
            set_rowhot(hit());
            return 0;
        }
        WM_MOUSELEAVE => {
            set_rowhot((-1, Zone::None));
            return 0;
        }
        WM_MOUSEWHEEL => {
            let r = next();
            redraw_list();
            return r;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetFocus(h);
            let (n, zone) = hit();
            if n < 0 {
                return 0;
            }
            match zone {
                Zone::Play => show_row(n as usize),
                Zone::Loop => toggle_member(n as usize),
                _ if msg == WM_LBUTTONDBLCLK => {
                    select_row(n as usize);
                    show_row(n as usize);
                }
                _ => {
                    select_row(n as usize);
                    SetCapture(h);
                    DRAG.with(|d| d.set(Some(Drag { from: n as usize, y, on: false, to: n as usize })));
                }
            }
            return 0;
        }
        WM_LBUTTONUP => {
            let d = DRAG.with(|d| d.take());
            if GetCapture() == h {
                ReleaseCapture();
            }
            if let Some(d) = d.filter(|d| d.on) {
                move_row(d.from, d.to);
            }
            redraw_list();
            return 0;
        }
        WM_CAPTURECHANGED => {
            DRAG.with(|d| d.set(None));
            redraw_list();
            return 0;
        }
        WM_RBUTTONDOWN => return 0,
        WM_RBUTTONUP => {
            let (n, _) = hit();
            if n >= 0 {
                SetFocus(h);
                select_row(n as usize);
                row_menu(None);
            } else {
                add_menu(None);
            }
            return 0;
        }
        WM_CONTEXTMENU => {
            row_menu(Some(h)); // the keyboard's menu key
            return 0;
        }
        WM_KEYDOWN => {
            if wp == VK_DELETE as usize {
                delete_selected();
                return 0;
            }
            if wp == VK_ESCAPE as usize && GetCapture() == h {
                ReleaseCapture();
                return 0;
            }
        }
        WM_SYSKEYDOWN if wp == VK_UP as usize || wp == VK_DOWN as usize => {
            let i = st(|s| s.index(s.sel)).unwrap_or(0);
            if wp == VK_DOWN as usize {
                move_row(i, i + 2);
            } else if i > 0 {
                move_row(i, i - 1);
            }
            return 0;
        }
        _ => {}
    }
    next()
}

// ---------------------------------------------------------------- applying settings to the window

fn invalidate(r: Option<RECT>) {
    // SAFETY: null rect means the whole window.
    unsafe { InvalidateRect(main_wnd(), r.as_ref().map_or(null(), |r| r), 0) };
}
fn redraw_controls() {
    for i in 0..defs().len() {
        // SAFETY: our own child windows.
        unsafe { InvalidateRect(ctl(i), null(), 0) };
    }
}

/// Colours, fonts and positions.
fn apply_look(h: HWND) {
    let (theme, accent, scale, top, page) = st(|s| {
        (s.cfg.s[0], ACCENTS[s.cfg.s[1]].1, SCALES[s.cfg.s[2]].1, s.cfg.on(T::TopMost), s.page)
    }).unwrap_or((1, ACCENTS[0].1, 100, false, 0));
    let dark = theme == 1 || theme == 0 && sys::windows_is_dark();
    PAL.with(|p| p.set(Pal { accent, ..if dark { DARK } else { LIGHT } }));
    let build = sys::build();
    // SAFETY: plain window management on our own windows. The two theme functions are only used on
    // Windows builds known to have them.
    unsafe {
        if build >= 17763 {
            if let Some(f) = sys::system_fn("uxtheme.dll", 135 as *const u8) {
                let f: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
                f(if dark { 2 } else { 3 });
            }
            if let Some(f) = sys::system_fn("uxtheme.dll", 136 as *const u8) {
                f();
            }
            if let Some(f) = sys::system_fn("dwmapi.dll", b"DwmSetWindowAttribute\0".as_ptr()) {
                let f: unsafe extern "system" fn(HWND, u32, *const i32, u32) -> i32 = std::mem::transmute(f);
                let v = dark as i32;
                f(h, if build >= 18985 { 20 } else { 19 }, &v, 4);
            }
        }
        // Fit small screens by shrinking rather than running off the edge.
        let mut frame: (RECT, RECT) = std::mem::zeroed();
        GetWindowRect(h, &mut frame.0);
        GetClientRect(h, &mut frame.1);
        let (fw, fh) = if IsIconic(h) != 0 { (16, 39) } else { (frame.0.right - frame.0.left - frame.1.right, frame.0.bottom - frame.0.top - frame.1.bottom) };
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let mut sc = DPI.with(|d| d.get()) * scale;
        if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
            let wa = mi.rcWork;
            sc = sc.min((wa.right - wa.left - fw) * 9600 / W).min((wa.bottom - wa.top - fh) * 9600 / H).max(4800);
        }
        SCALE.with(|s| s.set(sc));
        for f in FONTS.with(|f| f.get()) {
            if f != 0 {
                DeleteObject(f as HGDIOBJ);
            }
        }
        let mk = |size: i32, weight: i32| CreateFontW(-px(size), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, w!("Segoe UI")) as isize;
        FONTS.with(|f| f.set([mk(14, 400), mk(14, 600), mk(12, 400), mk(18, 600)]));
        let r = rc(0, 0, W, H);
        SetWindowPos(h, if top { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, r.right + fw, r.bottom + fh, SWP_NOMOVE | SWP_NOACTIVATE);
        for (i, d) in defs().iter().enumerate() {
            let c = ctl(i);
            let mut r = rc(d.x, d.y, d.w, d.h);
            if matches!(d.k, K::Field(_) | K::Global(_)) {
                r = RECT { left: r.left + px(9), right: r.right - px(8), top: r.top + px(8), bottom: r.bottom - px(5) };
            }
            MoveWindow(c, r.left, r.top, r.right - r.left, r.bottom - r.top, 0);
            SendMessageW(c, WM_SETFONT, font(if matches!(d.k, K::Label | K::Note) { SMALL } else { BODY }) as usize, 0);
            if d.k == K::List {
                SendMessageW(c, LB_SETITEMHEIGHT, 0, px(55) as isize);
                if let Some(f) = sys::system_fn("uxtheme.dll", b"SetWindowTheme\0".as_ptr()) {
                    let f: unsafe extern "system" fn(HWND, *const u16, *const u16) -> i32 = std::mem::transmute(f);
                    f(c, if dark { w!("DarkMode_Explorer") } else { w!("Explorer") }, null());
                }
            }
        }
    }
    show_page(page);
}

fn visible(d: &Def, page: u8, mode: usize) -> bool {
    if d.k == K::Button(B::Update) {
        return update_label().is_some();
    }
    d.pages & (1 << page) != 0 && (d.modes == 0 || d.modes & (1 << mode) != 0)
}
fn show_page(page: u8) {
    let mode = st(|s| {
        s.page = page;
        s.draft.c[C::Time as usize]
    }).unwrap_or(0);
    for (i, d) in defs().iter().enumerate() {
        // SAFETY: our own child windows.
        unsafe { ShowWindow(ctl(i), if visible(d, page, mode) { SW_SHOWNA } else { SW_HIDE }) };
    }
    redraw_controls();
    invalidate(None);
}

/// Text of the update button, or None when there is nothing to offer.
fn update_label() -> Option<String> {
    match update::state() {
        update::State::Available { version, .. } => Some(format!("Update to {version}")),
        update::State::Downloading => Some("Updating...".into()),
        update::State::Installed => Some("Restarting...".into()),
        _ => None,
    }
}
fn check_updates() {
    let h = main_wnd() as usize;
    // SAFETY: posting to a window that may be gone by then is harmless.
    update::check(move || unsafe { PostMessageW(h as HWND, MSG_UPDATE, 0, 0); });
}
fn install_update() {
    let h = main_wnd() as usize;
    // SAFETY: as above.
    update::install(move || unsafe { PostMessageW(h as HWND, MSG_UPDATE, 1, 0); });
    redraw_controls();
}
/// A check or an installation finished.
fn update_done(installing: bool) {
    match update::state() {
        update::State::Available { version, .. } => {
            let told = st(|s| std::mem::replace(&mut s.told, version.clone()) == version).unwrap_or(true);
            if !told {
                balloon(&format!("PresenceLoop {version} is available"), "Click here to open PresenceLoop, then press Update.");
            }
        }
        update::State::Installed => {
            // Start the new version; it waits for this one to close.
            let instance = st(|s| s.instance.clone()).unwrap_or_default();
            // SAFETY: plain query on our own window.
            let hidden = unsafe { IsWindowVisible(main_wnd()) == 0 };
            let args = format!("--after-update{}{}", if hidden { " --tray" } else { "" }, if instance.is_empty() { String::new() } else { format!(" --instance {instance}") });
            if let Ok(exe) = std::env::current_exe() {
                let (e, a) = (wide(&exe.to_string_lossy()), wide(&args));
                // SAFETY: NUL-terminated strings; runs our own, just verified, program.
                unsafe { ShellExecuteW(null_mut(), w!("open"), e.as_ptr(), a.as_ptr(), null(), SW_SHOWNORMAL) };
            }
            return quit();
        }
        update::State::Failed(e) if installing => {
            if message(&format!("{e}\n\nOpen the download page instead?"), MB_ICONWARNING | MB_YESNO) == IDYES {
                open(update::PAGE);
            }
        }
        _ => {}
    }
    show_page(st(|s| s.page).unwrap_or(0));
}
fn balloon(title: &str, text: &str) {
    // SAFETY: the struct is fully initialised and its texts NUL-terminated.
    unsafe {
        let mut n: NOTIFYICONDATAW = std::mem::zeroed();
        n.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        n.hWnd = main_wnd();
        n.uID = 1;
        n.uFlags = NIF_INFO;
        for (a, b) in n.szInfoTitle.iter_mut().take(63).zip(title.encode_utf16()) {
            *a = b;
        }
        for (a, b) in n.szInfo.iter_mut().take(255).zip(text.encode_utf16()) {
            *a = b;
        }
        Shell_NotifyIconW(NIM_MODIFY, &n);
    }
}

fn set_text(i: usize, s: &str) {
    let t = wide(s);
    LOADING.with(|l| l.set(true));
    // SAFETY: NUL-terminated text for our own control.
    unsafe { SetWindowTextW(ctl(i), t.as_ptr()) };
    LOADING.with(|l| l.set(false));
}
fn get_text(h: HWND) -> String {
    // SAFETY: buffer size matches what we pass.
    unsafe {
        let n = GetWindowTextLengthW(h).max(0) as usize;
        let mut b = vec![0u16; n + 1];
        let n = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&b[..n.min(b.len())])
    }
}

/// Puts the current profile and settings into the text boxes and the list.
fn load_controls() {
    let Some((draft, g, names, sel, page)) = st(|s| {
        let names: Vec<_> = s.cfg.profiles.iter().map(|p| wide(p.title())).collect();
        (s.draft.clone(), s.cfg.g.clone(), names, s.index(s.sel), s.page)
    }) else { return };
    for (i, d) in defs().iter().enumerate() {
        match d.k {
            K::Field(f) => set_text(i, &draft.f[f as usize]),
            K::Global(x) => set_text(i, &g[x as usize]),
            K::List => {
                let l = ctl(i);
                // SAFETY: standard list box messages; the text is only used by screen readers.
                unsafe {
                    let top = SendMessageW(l, LB_GETTOPINDEX, 0, 0);
                    SendMessageW(l, WM_SETREDRAW, 0, 0);
                    SendMessageW(l, LB_RESETCONTENT, 0, 0);
                    for n in &names {
                        SendMessageW(l, LB_ADDSTRING, 0, n.as_ptr() as isize);
                    }
                    SendMessageW(l, LB_SETTOPINDEX, top as usize, 0);
                    SendMessageW(l, LB_SETCURSEL, sel, 0);
                    SendMessageW(l, WM_SETREDRAW, 1, 0);
                    InvalidateRect(l, null(), 1);
                }
            }
            _ => {}
        }
    }
    show_page(page); // which timer fields show depends on the profile
}

const TIMER_TICK: usize = 1;
const TIMER_PREVIEW: usize = 2;
/// Runs only while the mouse is over a button, to notice it leaving.
const TIMER_HOT: usize = 3;
const MSG_RPC: u32 = WM_APP + 1;
const MSG_TRAY: u32 = WM_APP + 2;
const MSG_UPDATE: u32 = WM_APP + 3;
const TIMER_UPDATE: usize = 4;

/// Re-decides what to show and sets the next wake-up. No timer runs when nothing can change.
fn evaluate() {
    let next = st(|s| s.evaluate()).flatten();
    // SAFETY: timers belong to our window.
    unsafe {
        match next {
            Some(ms) => { SetTimer(main_wnd(), TIMER_TICK, ms as u32, None); }
            None => { KillTimer(main_wnd(), TIMER_TICK); }
        }
    }
    refresh_status();
}
fn refresh_status() {
    invalidate(Some(rc(FOOTER.0, FOOTER.1, FOOTER.2, FOOTER.3)));
    for (i, d) in defs().iter().enumerate() {
        if matches!(d.k, K::List | K::Power) {
            // SAFETY: our own child windows.
            unsafe { InvalidateRect(ctl(i), null(), 0) };
        }
    }
    invalidate(Some(rc(CARD.0, CARD.1, CARD.2, CARD.3)));
    tray(NIM_MODIFY);
}

fn tray(op: u32) {
    let tip = st(|s| format!("PresenceLoop: {}", s.status_line().0)).unwrap_or_default();
    // SAFETY: the struct is fully initialised and its text NUL-terminated.
    unsafe {
        let mut n: NOTIFYICONDATAW = std::mem::zeroed();
        n.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        n.hWnd = main_wnd();
        n.uID = 1;
        n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        n.uCallbackMessage = MSG_TRAY;
        n.hIcon = LoadImageW(GetModuleHandleW(null()), 1 as *const u16, IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_SHARED) as HICON;
        for (a, b) in n.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
            *a = b;
        }
        Shell_NotifyIconW(op, &n);
    }
}

fn hotkeys() {
    let Some(g) = st(|s| s.cfg.g.clone()) else { return };
    let mut bad = None;
    for (id, k) in [(1, G::HotkeyToggle), (2, G::HotkeyNext)] {
        let t = g[k as usize].trim();
        // SAFETY: hotkeys are registered to our own window.
        unsafe {
            UnregisterHotKey(main_wnd(), id);
            if !t.is_empty() {
                match live::parse_hotkey(t) {
                    Some((m, v)) if RegisterHotKey(main_wnd(), id, m | MOD_NOREPEAT, v) != 0 => {}
                    Some(_) => bad = Some(format!("Another app already uses {t}.")),
                    None => bad = Some(format!("\"{t}\" isn't a shortcut. Try Ctrl+Alt+H.")),
                }
            }
        }
    }
    st(|s| s.note = bad);
}

fn show_window() {
    let h = main_wnd();
    // SAFETY: our own window.
    unsafe {
        ShowWindow(h, if IsIconic(h) != 0 { SW_RESTORE } else { SW_SHOW });
        SetForegroundWindow(h);
    }
}

fn message(text: &str, flags: u32) -> i32 {
    let t = wide(text);
    // SAFETY: NUL-terminated strings.
    unsafe { MessageBoxW(main_wnd(), t.as_ptr(), w!("PresenceLoop"), flags) }
}

// ---------------------------------------------------------------- menus and actions

struct Item { text: String, checked: bool, off: bool, id: usize }
fn item(text: &str, id: usize) -> Item {
    Item { text: text.replace('&', "&&"), checked: false, off: false, id }
}
/// Shows a menu and returns the chosen id. Items with an empty text are separators.
fn menu(items: &[Item], at: Option<HWND>) -> Option<usize> {
    let h = main_wnd();
    // SAFETY: the menu is created, shown and destroyed here; no state is borrowed meanwhile.
    unsafe {
        let m = CreatePopupMenu();
        for i in items {
            if i.text.is_empty() {
                AppendMenuW(m, MF_SEPARATOR, 0, null());
                continue;
            }
            let t = wide(&i.text);
            AppendMenuW(m, MF_STRING | if i.checked { MF_CHECKED } else { 0 } | if i.off { MF_GRAYED } else { 0 }, i.id, t.as_ptr());
        }
        let mut pt = POINT { x: 0, y: 0 };
        match at {
            Some(c) => {
                let mut r: RECT = std::mem::zeroed();
                GetWindowRect(c, &mut r);
                pt = POINT { x: r.left, y: r.bottom };
            }
            None => {
                GetCursorPos(&mut pt);
                SetForegroundWindow(h);
            }
        }
        let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_LEFTALIGN | TPM_RIGHTBUTTON, pt.x, pt.y, 0, h, null());
        DestroyMenu(m);
        PostMessageW(h, WM_NULL, 0, 0);
        (r > 0).then_some(r as usize)
    }
}
fn pick(list: &[&str], current: usize, at: HWND) -> Option<usize> {
    let items: Vec<Item> = list.iter().enumerate().map(|(i, t)| Item { checked: i == current, ..item(t, i + 1) }).collect();
    menu(&items, Some(at)).map(|i| i - 1)
}

fn save_and_show() {
    st(|s| {
        s.note = None;
        s.save();
        s.on = true;
        s.show(s.sel);
    });
    evaluate();
}
fn toggle(on: Option<bool>) {
    st(|s| {
        s.on = on.unwrap_or(!s.on);
        s.note = None;
    });
    evaluate();
}
fn next_profile() {
    st(|s| {
        // The rotation set if there is one, otherwise simply every profile in order.
        let cur = s.active.unwrap_or(s.base);
        let n = live::next_in_rotation(&s.cfg, cur, None).unwrap_or_else(|| {
            let i = (s.index(cur) + 1) % s.cfg.profiles.len();
            s.cfg.profiles[i].uid
        });
        s.on = true;
        s.show(n);
        s.save();
    });
    evaluate();
}
fn quit() {
    st(|s| s.save());
    tray(NIM_DELETE);
    rpc::quit();
    // SAFETY: our own window; WM_DESTROY then ends the message loop.
    unsafe { DestroyWindow(main_wnd()) };
}

fn tray_menu() {
    let Some((mut items, on)) = st(|s| {
        let v: Vec<Item> = s.cfg.profiles.iter().take(40)
            .map(|p| Item { checked: s.active == Some(p.uid), ..item(p.title(), 1000 + p.uid as usize) }).collect();
        (v, s.on)
    }) else { return };
    items.push(item("", 0));
    items.push(item(if on { "Turn status off" } else { "Turn status on" }, 1));
    items.push(item("Next profile", 2));
    items.push(item("Open PresenceLoop", 3));
    if let Some(l) = update_label() {
        items.push(item(&l, 5));
    }
    items.push(item("", 0));
    items.push(item("Quit", 4));
    match menu(&items, None) {
        Some(1) => toggle(None),
        Some(2) => next_profile(),
        Some(3) => show_window(),
        Some(4) => quit(),
        Some(5) => install_update(),
        Some(n) if n > 1000 => {
            st(|s| {
                s.on = true;
                s.show((n - 1000) as u32);
                s.save();
            });
            evaluate();
        }
        _ => {}
    }
}

fn file_dialog(save: bool, name: &str) -> Option<PathBuf> {
    let mut buf = vec![0u16; 4096];
    if save {
        let safe: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(80).collect();
        for (a, b) in buf.iter_mut().take(200).zip(safe.encode_utf16()) {
            *a = b;
        }
    }
    let filter = if save { w!("PresenceLoop profile\0*.tpp\0") } else { w!("Profiles (*.tpp, *.crp)\0*.tpp;*.crp;*.ini\0All files\0*.*\0") };
    // SAFETY: buffer length matches; all strings are static or outlive the call.
    unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = main_wnd();
        o.lpstrFilter = filter;
        o.lpstrFile = buf.as_mut_ptr();
        o.nMaxFile = buf.len() as u32;
        o.lpstrDefExt = w!("tpp");
        o.Flags = OFN_NOCHANGEDIR | OFN_HIDEREADONLY | if save { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST };
        if (if save { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) }) == 0 {
            return None;
        }
    }
    let n = buf.iter().position(|c| *c == 0)?;
    Some(PathBuf::from(String::from_utf16(&buf[..n]).ok()?))
}

fn import(path: &std::path::Path) {
    let ok = std::fs::metadata(path).ok().filter(|m| m.is_file() && m.len() < 4 << 20).and_then(|_| std::fs::read(path).ok()).and_then(|b| {
        let t = String::from_utf8_lossy(&b).into_owned();
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let list = match read_crp(&t) {
            Some(p) => vec![p],
            None if t.contains("[profile]") => read_config(&t).profiles,
            None => return None,
        };
        st(|s| {
            s.save();
            for mut p in list {
                if p.t(F::Title).is_empty() {
                    p.set(F::Title, &stem);
                }
                s.add(p, usize::MAX - 1);
            }
            s.save();
        })
    });
    if ok.is_none() {
        message("That file isn't a PresenceLoop or CustomRP profile.", MB_ICONWARNING);
    }
    load_controls();
}

fn open(target: &str) {
    let t = wide(target);
    // SAFETY: `target` is always our own fixed address or our own settings folder.
    unsafe { ShellExecuteW(main_wnd(), w!("open"), t.as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

fn clicked(i: usize) {
    let Some(d) = defs().get(i) else { return };
    let at = ctl(i);
    match d.k {
        K::Tab(n) => show_page(n),
        K::Button(B::Save) => {
            save_and_show();
            redraw_controls();
        }
        K::Power => toggle(None),
        K::Button(B::New) => add_menu(Some(at)),
        K::Button(B::Import) => import_dialog(),
        K::Button(B::Update) => install_update(),
        K::Button(B::Settings) => {
            let now = st(|s| s.page).unwrap_or(0);
            show_page(if now == SETTINGS { 0 } else { SETTINGS });
        }
        K::Button(B::Shuffle) => {
            st(|s| {
                s.cfg.t[T::Shuffle as usize] = !s.cfg.on(T::Shuffle);
                s.save();
            });
            redraw_controls();
        }
        K::Button(B::Every) => {
            let cur = st(|s| s.rotate_ms() as u64 / 1000).unwrap_or(0);
            let names: Vec<&str> = EVERY.iter().map(|e| e.1).collect();
            if let Some(n) = pick(&names, EVERY.iter().position(|e| e.0 == cur).unwrap_or(usize::MAX), at) {
                st(|s| {
                    s.cfg.g[G::RotateSecs as usize] = EVERY[n].0.to_string();
                    s.rot_next = sys::now_ms() + s.rotate_ms();
                    s.save();
                });
                redraw_controls();
                evaluate();
            }
        }
        K::Button(B::Portal) => open("https://discord.com/developers/applications"),
        K::Button(B::Folder) => {
            if let Some(p) = st(|s| { s.save(); s.path.parent().map(|p| p.to_string_lossy().into_owned()) }).flatten() {
                open(&p);
            }
        }
        K::Button(B::Insert) => {
            let items: Vec<Item> = live::TOKENS.iter().enumerate().map(|(i, (t, d))| item(&format!("{d}\t{t}"), i + 1)).collect();
            if let Some(n) = menu(&items, Some(at)) {
                let page = st(|s| s.page).unwrap_or(0);
                let last = st(|s| s.last_edit).unwrap_or(0);
                let usable = |i: usize| defs().get(i).map_or(false, |d| d.pages & (1 << page) != 0 && matches!(d.k, K::Field(f) if !matches!(f, F::Title | F::AppId)));
                let first = [F::Details, F::LargeText][page.min(1) as usize];
                let target = if usable(last) { last } else { defs().iter().position(|d| d.k == K::Field(first)).unwrap_or(0) };
                let t = wide(live::TOKENS[n - 1].0);
                // SAFETY: inserts NUL-terminated text at the cursor of our own text box.
                unsafe {
                    SetFocus(ctl(target));
                    SendMessageW(ctl(target), EM_REPLACESEL, 1, t.as_ptr() as isize);
                }
            }
        }
        K::Choice(c) => {
            let list: &[&str] = match c { C::Type => &TYPES, C::Display => &DISPLAYS, C::Time => &TIMES };
            let cur = st(|s| s.draft.c[c as usize]).unwrap_or(0);
            if let Some(n) = pick(list, cur, at) {
                st(|s| s.draft.c[c as usize] = n);
                show_page(st(|s| s.page).unwrap_or(0));
            }
        }
        K::Setting(x) => {
            let cur = st(|s| s.cfg.s[x as usize]).unwrap_or(0);
            if let Some(n) = pick(&options(x), cur, at) {
                st(|s| {
                    s.cfg.s[x as usize] = n;
                    s.save();
                });
                if x == S::Pipe { evaluate() } else { apply_look(main_wnd()) }
                redraw_controls();
            }
        }
        K::Switch(t) => {
            st(|s| {
                let v = !s.cfg.on(t);
                s.cfg.t[t as usize] = v;
                if t == T::Startup && !startup(&s.instance, v) {
                    s.cfg.t[t as usize] = false;
                    s.note = Some("Windows didn't allow changing the startup entry.".into());
                }
                if t == T::Rotation {
                    s.rot_next = 0;
                    // Switching it on with nothing marked means "all of them".
                    if v && !s.cfg.profiles.iter().any(|p| p.rotate) {
                        s.cfg.profiles.iter_mut().for_each(|p| p.rotate = true);
                        s.draft.rotate = true;
                    }
                }
                s.save();
            });
            if t == T::Updates {
                schedule_updates(true);
            }
            if t == T::TopMost {
                apply_look(main_wnd());
            }
            redraw_controls();
            evaluate();
        }
        _ => {}
    }
}

/// Looks once now (or shortly after launch) and then daily, but only while the setting is on.
fn schedule_updates(now: bool) {
    let on = st(|s| s.cfg.on(T::Updates)).unwrap_or(false);
    // SAFETY: a timer on our own window.
    unsafe {
        if !on {
            KillTimer(main_wnd(), TIMER_UPDATE);
        } else if now {
            check_updates();
            SetTimer(main_wnd(), TIMER_UPDATE, 86_400_000, None);
        } else {
            SetTimer(main_wnd(), TIMER_UPDATE, 10_000, None);
        }
    }
}

fn run_name(instance: &str) -> String {
    if instance.is_empty() { "PresenceLoop".into() } else { format!("PresenceLoop-{instance}") }
}
fn startup(instance: &str, on: bool) -> bool {
    if !on {
        return sys::set_startup(&run_name(instance), None);
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let extra = if instance.is_empty() { String::new() } else { format!(" --instance {instance}") };
    sys::set_startup(&run_name(instance), Some(&format!("\"{}\" --tray{extra}", exe.display())))
}

fn set_hot(i: usize) {
    let old = HOT.with(|h| h.replace(i));
    if old == i {
        return;
    }
    // SAFETY: our own windows and timer.
    unsafe {
        for c in [old, i] {
            if c != usize::MAX {
                InvalidateRect(ctl(c), null(), 0);
            }
        }
        if i == usize::MAX { KillTimer(main_wnd(), TIMER_HOT); } else { SetTimer(main_wnd(), TIMER_HOT, 100, None); }
    }
    invalidate(Some(rc(FOOTER.0, FOOTER.1, FOOTER.2, FOOTER.3)));
}

fn edited(i: usize) {
    if LOADING.with(|l| l.get()) {
        return;
    }
    let Some(d) = defs().get(i) else { return };
    let t = get_text(ctl(i));
    match d.k {
        K::Field(f) => {
            st(|s| s.draft.f[f as usize] = t);
            let (x, y, w, h) = PREVIEW;
            invalidate(Some(rc(x, y, w, h)));
            invalidate(Some(rc(FOOTER.0, FOOTER.1, FOOTER.2, FOOTER.3)));
            if f == F::Title {
                if let Some(l) = defs().iter().position(|d| d.k == K::List) {
                    // SAFETY: our own child window.
                    unsafe { InvalidateRect(ctl(l), null(), 0) };
                }
            }
        }
        K::Global(g) => { st(|s| s.cfg.g[g as usize] = t); }
        _ => {}
    }
}

/// Commands from the command line, either ours at launch or forwarded by a second copy.
fn command(args: &[String]) {
    let mut it = args.iter();
    let mut any = false;
    while let Some(a) = it.next() {
        match a.as_str() {
            "--next" => next_profile(),
            "--on" => toggle(Some(true)),
            "--off" => toggle(Some(false)),
            "--toggle" => toggle(None),
            "--quit" => return quit(),
            "--tray" => {}
            "--profile" => {
                let name = it.next().map(|s| s.to_lowercase()).unwrap_or_default();
                st(|s| {
                    if let Some(u) = s.cfg.profiles.iter().find(|p| p.title().to_lowercase() == name).map(|p| p.uid) {
                        s.on = true;
                        s.show(u);
                        s.save();
                    }
                });
                evaluate();
            }
            _ => continue,
        }
        any = true;
    }
    if !any {
        show_window();
    }
}

// ---------------------------------------------------------------- window procedure and start-up

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            MAIN.with(|m| m.set(h));
            let inst = GetModuleHandleW(null());
            for (i, d) in defs().iter().enumerate() {
                let (class, style, text) = match d.k {
                    K::Label => (w!("STATIC"), SS_NOPREFIX | SS_ENDELLIPSIS, d.text),
                    K::Note => (w!("STATIC"), SS_NOPREFIX, d.text),
                    K::Field(_) | K::Global(_) => (w!("EDIT"), WS_TABSTOP | ES_AUTOHSCROLL as u32, ""),
                    K::List => (w!("LISTBOX"), WS_TABSTOP | WS_VSCROLL | (LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32, ""),
                    _ => (w!("BUTTON"), WS_TABSTOP | BS_OWNERDRAW as u32, d.text),
                };
                let t = wide(text);
                let c = CreateWindowExW(0, class, t.as_ptr(), WS_CHILD | style, 0, 0, 10, 10, h, (FIRST_ID + i) as HMENU, inst, null());
                CONTROLS.with(|v| v.borrow_mut().push(c));
                if matches!(d.k, K::Field(_) | K::Global(_)) {
                    let hint = wide(d.text);
                    SendMessageW(c, EM_SETCUEBANNER, 1, hint.as_ptr() as isize);
                    SendMessageW(c, EM_SETLIMITTEXT, 1000, 0);
                }
            }
            let l = ctl(find(K::List));
            LISTPROC.with(|p| p.set(SetWindowLongPtrW(l, GWLP_WNDPROC, listproc as usize as isize)));
            DragAcceptFiles(h, 1);
            0
        }
        WM_PAINT => {
            paint(h);
            0
        }
        WM_ERASEBKGND => 1,
        WM_DRAWITEM => {
            if lp != 0 {
                draw_item(&*(lp as *const DRAWITEMSTRUCT));
            }
            1
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN => {
            let p = PAL.with(|p| p.get());
            let dc = wp as HDC;
            let (ink, back) = match msg {
                WM_CTLCOLOREDIT => (p.text, p.field),
                WM_CTLCOLORLISTBOX => (p.text, p.side),
                _ => (p.dim, p.bg),
            };
            SetTextColor(dc, bgr(ink));
            SetBkColor(dc, bgr(back));
            brush(dc, back) as LRESULT
        }
        WM_COMMAND => {
            let (id, code) = (wp & 0xFFFF, (wp >> 16) as u32 & 0xFFFF);
            let i = id.wrapping_sub(FIRST_ID);
            let Some(d) = defs().get(i) else { return 0 };
            match (d.k, code) {
                // Arrow keys; the mouse is handled in listproc.
                (K::List, LBN_SELCHANGE) => select_row(SendMessageW(ctl(i), LB_GETCURSEL, 0, 0).max(0) as usize),
                (K::Field(_) | K::Global(_), EN_CHANGE) => edited(i),
                (K::Field(_) | K::Global(_), EN_SETFOCUS | EN_KILLFOCUS) => {
                    if code == EN_SETFOCUS {
                        st(|s| s.last_edit = i);
                    } else if matches!(d.k, K::Global(_)) {
                        if matches!(d.k, K::Global(G::HotkeyToggle | G::HotkeyNext)) {
                            hotkeys();
                        }
                        st(|s| s.save());
                        evaluate();
                    }
                    invalidate(Some(rc(d.x - 1, d.y - 1, d.w + 2, d.h + 2)));
                }
                (K::Button(_) | K::Tab(_) | K::Switch(_) | K::Power | K::Choice(_) | K::Setting(_), BN_CLICKED) => clicked(i),
                _ => {}
            }
            0
        }
        WM_TIMER => {
            if wp == TIMER_TICK {
                evaluate();
            } else if wp == TIMER_UPDATE {
                schedule_updates(true);
            } else if wp == TIMER_HOT {
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                if WindowFromPoint(pt) != ctl(HOT.with(|h| h.get())) {
                    set_hot(usize::MAX);
                }
            } else {
                if st(|s| s.rotating()).unwrap_or(false) {
                    InvalidateRect(ctl(find(K::List)), null(), 0);
                    invalidate(Some(rc(CARD.0, CARD.1, CARD.2, CARD.3)));
                }
                st(|s| s.sample_cpu());
                let (x, y, w, hh) = PREVIEW;
                invalidate(Some(rc(x, y, w, hh)));
            }
            0
        }
        MSG_RPC => {
            let (status, note) = rpc::status();
            let fresh = st(|s| {
                let n = rpc::sessions();
                let fresh = n != s.sessions && matches!(status, Status::Connected(_));
                if fresh {
                    s.sessions = n;
                    s.connected_ms = sys::now_ms();
                }
                s.status = status;
                s.note = note.map(|n| format!("Discord: {n}"));
                fresh
            }).unwrap_or(false);
            if fresh { evaluate() } else { refresh_status() }
            0
        }
        MSG_UPDATE => {
            update_done(wp == 1);
            0
        }
        MSG_TRAY => {
            match lp as u32 {
                WM_LBUTTONUP | NIN_BALLOONUSERCLICK => show_window(),
                WM_RBUTTONUP => tray_menu(),
                _ => {}
            }
            0
        }
        WM_HOTKEY => {
            if wp == 1 { toggle(None) } else { next_profile() }
            0
        }
        WM_COPYDATA => {
            let c = &*(lp as *const COPYDATASTRUCT);
            if c.dwData == 0x5450 && c.cbData <= 16_384 && !c.lpData.is_null() {
                let b = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize);
                let args: Vec<String> = String::from_utf8_lossy(b).split('\n').filter(|s| !s.is_empty()).map(String::from).collect();
                command(&args);
            }
            1
        }
        WM_DROPFILES => {
            let d = wp as HDROP;
            let mut paths = Vec::new();
            for i in 0..DragQueryFileW(d, u32::MAX, null_mut(), 0).min(50) {
                let mut b = vec![0u16; DragQueryFileW(d, i, null_mut(), 0) as usize + 1];
                let n = DragQueryFileW(d, i, b.as_mut_ptr(), b.len() as u32) as usize;
                paths.push(PathBuf::from(String::from_utf16_lossy(&b[..n.min(b.len())])));
            }
            DragFinish(d);
            for p in paths {
                import(&p);
            }
            0
        }
        WM_SHOWWINDOW => {
            // The once-a-second preview only runs while someone can see it.
            if wp != 0 { SetTimer(h, TIMER_PREVIEW, 1000, None); } else { KillTimer(h, TIMER_PREVIEW); }
            0
        }
        WM_SIZE => {
            if wp as u32 == SIZE_MINIMIZED { KillTimer(h, TIMER_PREVIEW); } else if IsWindowVisible(h) != 0 { SetTimer(h, TIMER_PREVIEW, 1000, None); }
            0
        }
        WM_DPICHANGED => {
            DPI.with(|d| d.set((wp & 0xFFFF) as i32));
            let r = &*(lp as *const RECT);
            SetWindowPos(h, null_mut(), r.left, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            apply_look(h);
            0
        }
        WM_SETTINGCHANGE => {
            if st(|s| s.cfg.s[S::Theme as usize] == 0).unwrap_or(false) && sys::windows_is_dark() != PAL.with(|p| p.get()).dark {
                apply_look(h);
            }
            0
        }
        WM_TIMECHANGE => {
            evaluate();
            0
        }
        WM_POWERBROADCAST => {
            evaluate();
            1
        }
        WM_SETCURSOR => {
            let i = (GetDlgCtrlID(wp as HWND) as usize).wrapping_sub(FIRST_ID);
            let button = defs().get(i).map_or(false, |d| !matches!(d.k, K::Label | K::Note | K::Field(_) | K::Global(_) | K::List));
            set_hot(if button { i } else { usize::MAX });
            DefWindowProcW(h, msg, wp, lp)
        }
        WM_CLOSE => {
            st(|s| s.save());
            if st(|s| s.cfg.on(T::CloseToTray)).unwrap_or(false) {
                ShowWindow(h, SW_HIDE);
            } else {
                quit();
            }
            0
        }
        WM_ENDSESSION => {
            if wp != 0 {
                st(|s| s.save());
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => {
            if msg != 0 && msg == TASKBAR.with(|t| t.get()) {
                tray(NIM_ADD); // Explorer restarted
                return 0;
            }
            DefWindowProcW(h, msg, wp, lp)
        }
    }
}

pub fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut instance = String::new();
    if let Some(i) = args.iter().position(|a| a == "--instance") {
        args.remove(i);
        if i < args.len() {
            instance = args.remove(i).chars().filter(|c| c.is_ascii_alphanumeric()).take(20).collect();
        }
    }
    if args.iter().any(|a| a == "--help" || a == "/?") {
        message("Options:\n\n--tray\t\tStart hidden in the tray\n--profile \"Name\"\tShow a profile\n--next\t\tShow the next profile\n--on, --off, --toggle\tStatus on or off\n--quit\t\tClose PresenceLoop\n--instance Name\tRun a separate copy with its own settings", MB_OK);
        return;
    }
    let class = wide(&format!("PresenceLoop-{instance}"));
    // SAFETY: standard start-up of a single-window Win32 program.
    unsafe {
        let lock = wide(&format!("Local\\PresenceLoop-{instance}"));
        let mut mutex = CreateMutexW(null(), 0, lock.as_ptr());
        let mut taken = GetLastError() == ERROR_ALREADY_EXISTS;
        if let Some(i) = args.iter().position(|a| a == "--after-update") {
            args.remove(i);
            for _ in 0..75 {
                if !taken {
                    break;
                }
                CloseHandle(mutex);
                std::thread::sleep(std::time::Duration::from_millis(200));
                mutex = CreateMutexW(null(), 0, lock.as_ptr());
                taken = GetLastError() == ERROR_ALREADY_EXISTS;
            }
        }
        if taken {
            let other = FindWindowW(class.as_ptr(), null());
            if !other.is_null() {
                let text = args.join("\n");
                let c = COPYDATASTRUCT { dwData: 0x5450, cbData: text.len() as u32, lpData: text.as_ptr() as *mut _ };
                let mut pid = 0;
                GetWindowThreadProcessId(other, &mut pid);
                AllowSetForegroundWindow(pid);
                // An empty message still means "show yourself".
                let c = if text.is_empty() { COPYDATASTRUCT { cbData: 1, lpData: b"\n".as_ptr() as *mut _, ..c } } else { c };
                SendMessageTimeoutW(other, WM_COPYDATA, 0, &c as *const _ as isize, SMTO_ABORTIFHUNG, 3000, null_mut());
            }
            return;
        }
        if args.iter().any(|a| a == "--quit") {
            return;
        }

        let path = sys::config_path(&instance);
        if !path.exists() {
            // Renamed from TinyPresence: carry the settings over once, leaving the old file alone.
            if let Some(old) = sys::old_config_path(&instance).and_then(|p| std::fs::read(p).ok()) {
                let _ = sys::save(&path, &String::from_utf8_lossy(&old));
            }
        }
        let cfg = match std::fs::read(&path) {
            Ok(b) => read_config(&String::from_utf8_lossy(&b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
            Err(e) => {
                // Don't start with blank settings: saving would overwrite the real ones.
                message(&format!("Couldn't read your settings, so PresenceLoop stopped to keep them safe.\n\n{}\n{e}", path.display()), MB_ICONERROR);
                return;
            }
        };
        let now = sys::now_ms();
        let mut s = St {
            path, sel: 0, draft: Profile::default(), page: 0,
            on: cfg.on(T::ShowOnLaunch),
            base: cfg.profiles[cfg.base].uid,
            rot: cfg.profiles[cfg.base].uid,
            rule: None, overruled: None, rot_next: 0, active: None, away: false, shown_ms: now, started_ms: now, connected_ms: now, sessions: 0,
            status: Status::Off, note: None, cpu_prev: sys::cpu_times(), cpu_at: now, cpu: 0,
            next_uid: cfg.profiles.len() as u32 + 1, last_edit: 0, told: String::new(), instance, cfg,
        };
        s.rot_next = if s.cfg.profiles[s.cfg.base].rotate { now + s.rotate_ms() } else { 0 };
        s.select(s.base);
        let old_name = run_name(&s.instance).replace("PresenceLoop", "TinyPresence");
        let was_old = sys::startup_enabled(&old_name);
        if was_old {
            sys::set_startup(&old_name, None); // our own entry under the old name
        }
        let was = was_old || sys::startup_enabled(&run_name(&s.instance));
        s.cfg.t[T::Startup as usize] = was;
        if was {
            startup(&s.instance, true); // keeps the entry right if the program was moved
        }
        let hidden = s.cfg.on(T::StartHidden) || args.iter().any(|a| a == "--tray");
        STATE.with(|x| *x.borrow_mut() = Some(s));

        let inst = GetModuleHandleW(null());
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: inst,
            hIcon: LoadIconW(inst, 1 as *const u16),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc);
        TASKBAR.with(|t| t.set(RegisterWindowMessageW(w!("TaskbarCreated"))));
        let h = CreateWindowExW(0, class.as_ptr(), w!("PresenceLoop"), WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN,
            CW_USEDEFAULT, CW_USEDEFAULT, 1003, 649, null_mut(), null_mut(), inst, null());
        if h.is_null() {
            message("Windows couldn't create the window.", MB_ICONERROR);
            return;
        }
        let dc = GetDC(h);
        let mut dpi = GetDeviceCaps(dc, LOGPIXELSX as i32);
        ReleaseDC(h, dc);
        if let Some(f) = sys::system_fn("user32.dll", b"GetDpiForWindow\0".as_ptr()) {
            let f: unsafe extern "system" fn(HWND) -> u32 = std::mem::transmute(f);
            dpi = f(h) as i32;
        }
        DPI.with(|d| d.set(dpi.max(96)));
        apply_look(h);
        load_controls();
        tray(NIM_ADD);
        hotkeys();
        let target = h as usize;
        let worker = rpc::start(move || {
            PostMessageW(target as HWND, MSG_RPC, 0, 0);
        });
        let actions: Vec<String> = args.into_iter().filter(|a| a != "--tray").collect();
        if !hidden {
            show_window();
        }
        evaluate();
        update::clean();
        schedule_updates(false);
        if !actions.is_empty() {
            command(&actions);
        }

        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if m.message == WM_KEYDOWN {
                let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                if ctrl && m.wParam == b'S' as usize {
                    save_and_show();
                    redraw_controls();
                    continue;
                }
                if ctrl && m.wParam == b'D' as usize {
                    duplicate();
                    continue;
                }
                if m.wParam == VK_F2 as usize {
                    rename();
                    continue;
                }
                if m.wParam == VK_RETURN as usize {
                    let id = GetDlgCtrlID(m.hwnd) as usize;
                    match defs().get(id.wrapping_sub(FIRST_ID)).map(|d| d.k) {
                        Some(K::Field(_) | K::List) => save_and_show(),
                        Some(K::Global(_)) => { SetFocus(h); }
                        Some(_) => { SendMessageW(m.hwnd, BM_CLICK, 0, 0); }
                        None => {}
                    }
                    continue;
                }
            }
            if IsDialogMessageW(h, &m) == 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        if let Some(t) = worker {
            let _ = t.join(); // lets the goodbye to Discord finish
        }
    }
}
