//! The window, the tray icon, and the glue between them and the rest.
//!
//! On the left the statuses, each with a switch. In the middle the selected one the way Discord shows it.
//! On the right everything that can be set, with its present value. Clicking there or on a part of the card
//! opens a bubble about it, and changes go to Discord by themselves.
//!
//! `scene` lists every control that should exist right now; `layout` makes the real windows match it.
//! They are standard buttons and text boxes with our own drawing, so Tab, Enter and screen readers work.
//!
//! Rule used throughout: `STATE` is only borrowed for short stretches that make no call which could
//! send a window message, because such a message would re-enter this code.
use crate::gfx::{Canvas, Icon};
use crate::img::{self, Got};
use presenceloop_core::account;
use presenceloop_core::lang::{self, tr as t, trf as tf};
use presenceloop_core::live::{self, Local, View};
use presenceloop_core::model::*;
use presenceloop_core::state::{clock, St, Tone};
use presenceloop_core::sys::{self, wide};
use presenceloop_core::{rpc, update};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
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

// ---------------------------------------------------------------- what there is to click

/// Identifies a control and says what it does.
#[derive(Clone, Copy, PartialEq, Debug)]
enum A {
    // The list of statuses, and Discord as a whole.
    List, New, Power, Settings, Update, Later,
    // About the selected status: when it shows, how long a turn lasts, and what opens a bubble.
    Show(u8), Less, Every, Longer, Open(Bub),
    // On the card: these open a bubble.
    Banner, Verb, Big, Small, Line(u8), Timer, Btn(u8),
    // In a bubble.
    Close, Pic(u8), PicPage(bool), RemovePic, Symbol(u8), Live, Kind(u8), Time(u8), Preset(u16), Text(F), Date(D),
    Program, Hours(bool), Day(u8), Shown, Login, BannerLink, Duplicate, Delete,
    // Settings.
    Toggle(T), Set(S), Idle, Refresh, Key(G), Import, Folder,
    /// Text that is only drawn.
    Label,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum D { Start, End, From, To }

/// Which bubble is open, if any.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Bub { No, Banner, Verb, Big, Small, Line(u8), Timer, Btn, When, Extra }

#[derive(Clone, Copy, PartialEq)]
enum Y {
    /// Plain text that lights up under the mouse.
    Text,
    /// The same with a visible background; `Main` is the one in the accent colour.
    Box, Main,
    /// One of several choices in a bubble, or a round day.
    Choice(bool), Day(bool),
    /// A line of the settings: a switch, or a value to click on.
    Switch(bool), Value,
    Icon(Icon), Picture, Edit, Date, List,
    Label { bold: bool, dim: bool, wrap: bool },
}
#[derive(Clone, PartialEq)]
struct Node { a: A, x: i32, y: i32, w: i32, h: i32, style: Y, text: String, value: String }

// ---------------------------------------------------------------- layout
//
// Every gap and size comes from the Fibonacci sequence: 3 5 8 13 21 34 55 89 144 233 377 610 987.
// The window is 987 x 610, the sidebar 233 and the card 377.

const W: i32 = 987;
const H: i32 = 610;
const SIDE: i32 = 233;
const CX: i32 = SIDE + 34;
const CY: i32 = 21;
const CW: i32 = 377;
const CH: i32 = 568;
/// The activity inside the profile card.
const AX: i32 = CX + 13;
const AY: i32 = CY + 152;
const AW: i32 = CW - 26;
const BX: i32 = SIDE + 432;
const BW: i32 = 290;
const ROW: i32 = 62;
const FIRST_ID: usize = 100;
const SYMBOLS: [&str; 12] = ["♡", "✧", "☆", "♪", "☾", "✿", "⸝⸝", "ツ", "∞", "→", "<3", ":3"];
const WEEK: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const IDLE: [u32; 7] = [0, 5, 10, 15, 30, 60, 120];
const REFRESH: [u32; 5] = [15, 30, 60, 120, 300];

/// The parts of the window's state that aren't worth keeping between runs.
#[derive(Clone, Copy)]
struct Ui { page: bool, bub: Bub, pics: usize, rec: Option<G>, later: bool }

/// The box at the bottom of the sidebar.
fn foot_height() -> i32 {
    if update_label().is_some() { 131 } else { 89 }
}
/// Top of the timer, which follows the last line of text.
fn timer_y(s: &St) -> i32 {
    AY + 42 + s.draft.lines().len() as i32 * 27
}
/// Bottom of the activity, below which problems are explained.
fn card_end(s: &St) -> i32 {
    AY + 173 + buttons(s).len().max(1) as i32 * 42 + 5
}
fn buttons(s: &St) -> Vec<String> {
    [F::B1Text, F::B2Text].iter().map(|&f| s.draft.t(f).to_string()).filter(|b| !b.is_empty()).collect()
}
/// "09:00-17:00" as two times; None when it is blank or something more elaborate.
fn range(s: &str) -> Option<(Local, Local)> {
    let (a, b) = s.split_once('-')?;
    let f = |t: &str| {
        let t = t.trim();
        live::parse_date(&format!("2000-01-01 {}", if t.contains(':') { t.to_string() } else { format!("{t}:00") }))
    };
    Some((f(a)?, f(b)?))
}

/// The settings page: columns of titled groups of lines.
fn groups(s: &St, ui: &Ui) -> [Vec<(&'static str, Vec<(A, &'static str, String)>)>; 2] {
    let no = String::new;
    let set = |x: S| t(options(x)[s.cfg.s[x as usize]]).to_string();
    let minutes = s.cfg.number(G::IdleMinutes, 0, 0, 100_000);
    let key = |g: G| {
        let k = s.cfg.g[g as usize].trim();
        if ui.rec == Some(g) { t("Press the keys").to_string() } else if k.is_empty() { t("None").to_string() } else { k.to_string() }
    };
    let sw = |x: T, l: &'static str| (A::Toggle(x), l, no());
    [
        vec![
            ("Starting up", vec![sw(T::Startup, "Start with the computer"), sw(T::StartHidden, "Open in the background"), sw(T::ShowOnLaunch, "Go live right away"),
                sw(T::CloseToTray, "Keep running when closed"), sw(T::Updates, "Check for updates")]),
            ("Shortcuts", vec![(A::Key(G::HotkeyToggle), "Hide or show my status", key(G::HotkeyToggle)), (A::Key(G::HotkeyNext), "Next status", key(G::HotkeyNext))]),
            ("Backup", vec![(A::Import, "Import statuses", t("Choose a file").into()), (A::Folder, "Settings folder", t("Open").into())]),
        ],
        vec![
            ("Look", vec![(A::Set(S::Theme), "Theme", set(S::Theme)), (A::Set(S::Accent), "Accent colour", set(S::Accent)), (A::Set(S::Lang), "Language", set(S::Lang)),
                (A::Set(S::Scale), "Size", set(S::Scale)), sw(T::TopMost, "Always on top")]),
            ("Discord", vec![(A::Set(S::Pipe), "Which Discord", set(S::Pipe)),
                (A::Idle, "Hide when I'm away", if minutes == 0 { t("Never").into() } else { tf("After {0} min", &[&minutes.to_string()]) }),
                (A::Refresh, "Refresh live text", tf("Every {0} s", &[&(s.refresh_ms() / 1000).to_string()])),
                sw(T::Pictures, "Load pictures")]),
        ],
    ]
}
const GROUP_ROW: i32 = 36;
fn group_boxes(s: &St, ui: &Ui) -> Vec<(i32, i32, i32, &'static str, Vec<(A, &'static str, String)>)> {
    let mut out = Vec::new();
    for (c, col) in groups(s, ui).into_iter().enumerate() {
        let mut y = 68;
        for (title, rows) in col {
            let h = 34 + rows.len() as i32 * GROUP_ROW;
            out.push((SIDE + 21 + c as i32 * 362, y, h, title, rows));
            y += h + 13;
        }
    }
    out
}

/// Everything in the open bubble, with `y` counted from the bubble's top, and its height.
fn bubble(s: &St, ui: &Ui) -> (&'static str, Vec<Node>, i32) {
    let mut v: Vec<Node> = Vec::new();
    let (ix, iw) = (BX + 13, BW - 26);
    let mut y = 55;
    let node = |a: A, x: i32, y: i32, w: i32, h: i32, style: Y, text: &str| Node { a, x, y, w, h, style, text: text.into(), value: String::new() };
    let small = Y::Label { bold: false, dim: true, wrap: false };
    let plain = Y::Label { bold: false, dim: false, wrap: false };
    let title = match ui.bub {
        Bub::No => return ("", v, 0),
        Bub::Banner => {
            v.push(node(A::Login, ix, y, iw, 34, Y::Main, t("Use my Discord banner")));
            y += 42;
            v.push(node(A::Label, ix, y, iw, 72, Y::Label { bold: false, dim: true, wrap: true }, t("Discord opens in your browser and asks for your permission. PresenceLoop only keeps the banner.")));
            y += 68;
            v.push(node(A::BannerLink, ix, y, iw, 34, Y::Edit, t("Or paste an image link")));
            y += 42;
            v.push(node(A::Label, ix, y, iw, 34, Y::Label { bold: false, dim: true, wrap: true }, t("This only changes the preview, not your Discord profile.")));
            y += 34;
            "Your banner"
        }
        Bub::Verb => {
            for (i, k) in TYPES.iter().enumerate() {
                v.push(node(A::Kind(i as u8), ix, y, iw, 34, Y::Choice(s.draft.c[0] == i), t(k)));
                y += 36;
            }
            if s.draft.c[0] != 0 {
                y += 5;
                v.push(node(A::Text(F::Name), ix, y, iw, 34, Y::Edit, s.app_name()));
                y += 42;
            }
            "What are you doing?"
        }
        Bub::Big | Bub::Small => {
            let big = ui.bub == Bub::Big;
            let all = gallery(s);
            let pages = all.len().div_ceil(9).max(1);
            let page = ui.pics.min(pages - 1);
            if pages > 1 {
                v.push(node(A::PicPage(false), BX + BW - 110, 13, 30, 30, Y::Icon(Icon::Left), t("Previous")));
                v.push(node(A::PicPage(true), BX + BW - 80, 13, 30, 30, Y::Icon(Icon::Right), t("Next")));
            }
            let here = all.iter().skip(page * 9).take(9).count() as i32;
            for i in 0..here {
                v.push(node(A::Pic(i as u8), ix + i % 3 * 91, y + i / 3 * 91, 82, 82, Y::Picture, &all[page * 9 + i as usize]));
            }
            if here == 0 {
                v.push(node(A::Label, ix, y, iw, 34, Y::Label { bold: false, dim: true, wrap: true }, t("The pictures you use will show up here.")));
                y += 42;
            }
            y += (here + 2) / 3 * 91 + if here > 0 { 4 } else { 0 };
            let (key, text, link) = if big { (F::LargeKey, F::LargeText, F::LargeUrl) } else { (F::SmallKey, F::SmallText, F::SmallUrl) };
            v.push(node(A::Text(key), ix, y, iw, 34, Y::Edit, t("Paste an image or GIF link")));
            y += 42;
            if !s.draft.t(key).is_empty() {
                if !big || !s.draft.lines().contains(&F::LargeText) {
                    v.push(node(A::Text(text), ix, y, iw, 34, Y::Edit, t("Text on hover")));
                    y += 42;
                }
                v.push(node(A::Text(link), ix, y, iw - 97, 34, Y::Edit, t("Link when clicked")));
                v.push(node(A::RemovePic, ix + iw - 89, y, 89, 34, Y::Box, t("Remove")));
                y += 42;
            }
            if big { "Pick a picture" } else { "Pick a small picture" }
        }
        Bub::Line(n) => {
            for (i, k) in SYMBOLS.iter().enumerate() {
                let i = i as i32;
                v.push(node(A::Symbol(i as u8), ix + i % 6 * 45, y + i / 6 * 42, 39, 38, Y::Box, k));
            }
            y += 89;
            v.push(node(A::Live, ix, y, iw, 34, Y::Box, t("Insert live text")));
            y += 42;
            let link = match s.draft.lines().get(n as usize).copied().unwrap_or(F::LargeText) { F::Details => Some(F::DetailsUrl), F::State => Some(F::StateUrl), _ => None };
            if let Some(f) = link {
                v.push(node(A::Text(f), ix, y, iw, 34, Y::Edit, t("Link when clicked")));
                y += 42;
            }
            "Type on your card"
        }
        Bub::Timer => {
            for k in s.draft.timers() {
                v.push(node(A::Time(k as u8), ix, y, iw, 30, Y::Choice(s.draft.c[2] == k), t(TIMES[k])));
                y += 32;
            }
            y += 8;
            match s.draft.c[2] {
                5 => for (d, l) in [(D::Start, "Start"), (D::End, "End")] {
                    v.push(node(A::Label, ix, y, 72, 34, plain, t(l)));
                    v.push(node(A::Date(d), ix + 80, y, iw - 80, 34, Y::Date, t(l)));
                    y += 42;
                },
                6 | 7 => {
                    v.push(node(A::Text(F::Minutes), ix, y, 63, 34, Y::Edit, t("Minutes")));
                    for (i, m) in [5, 25, 60, 90].iter().enumerate() {
                        v.push(node(A::Preset(*m), ix + 71 + i as i32 * 49, y, 46, 34, Y::Box, &m.to_string()));
                    }
                    y += 42;
                }
                8 => {
                    v.push(node(A::Label, ix, y, iw, 21, small, t("Hours : minutes : seconds")));
                    v.push(node(A::Text(F::Elapsed), ix, y + 21, iw, 34, Y::Edit, "627:17:36"));
                    y += 63;
                }
                _ => {}
            }
            "Timer"
        }
        Bub::Btn => {
            for (a, b) in [(F::B1Text, F::B1Url), (F::B2Text, F::B2Url)] {
                if b == F::B2Url && s.draft.t(F::B1Text).is_empty() && s.draft.t(F::B2Text).is_empty() {
                    break;
                }
                v.push(node(A::Text(a), ix, y, iw, 34, Y::Edit, t("Button text")));
                v.push(node(A::Text(b), ix, y + 39, iw, 34, Y::Edit, "https://"));
                y += 86;
            }
            v.push(node(A::Label, ix, y, iw, 34, Y::Label { bold: false, dim: true, wrap: true }, t("Discord hides your own buttons from you. Your friends do see them.")));
            y += 39;
            "Buttons"
        }
        Bub::When => {
            let d = &s.draft;
            v.push(node(A::Label, ix, y - 5, iw, 21, small, t("Only show it")));
            y += 21;
            let right = |a: A, y: i32, text: &str| node(a, ix + 140, y, iw - 140, 34, Y::Box, text);
            v.push(node(A::Label, ix, y, 137, 34, plain, t("With this app")));
            v.push(right(A::Program, y, if d.t(F::Programs).is_empty() { t("Choose") } else { d.t(F::Programs) }));
            y += 39;
            v.push(node(A::Label, ix, y, 60, 34, plain, t("Between")));
            if d.t(F::Hours).is_empty() {
                v.push(right(A::Hours(true), y, t("Any time")));
            } else {
                if range(d.t(F::Hours)).is_some() {
                    v.push(node(A::Date(D::From), ix + 76, y, 72, 34, Y::Date, t("Start")));
                    v.push(node(A::Date(D::To), ix + 156, y, 72, 34, Y::Date, t("End")));
                } else {
                    v.push(node(A::Text(F::Hours), ix + 76, y, 152, 34, Y::Edit, "09:00-17:00"));
                }
                v.push(node(A::Hours(false), ix + iw - 30, y, 30, 34, Y::Icon(Icon::Close), t("Any time")));
            }
            y += 42;
            let days = live::day_set(d.t(F::Days));
            for (i, n) in WEEK.iter().enumerate() {
                v.push(node(A::Day(i as u8), ix + i as i32 * 38, y, 34, 34, Y::Day(days[i]), t(n)));
            }
            y += 36;
            v.push(node(A::Label, ix, y, iw, 21, small, s.may_show_text()));
            y += 26;
            "When it shows"
        }
        Bub::Extra => {
            let d = &s.draft;
            let view = live::build(d, &s.ctx(d.uid));
            let right = |a: A, y: i32, text: &str| node(a, ix + 140, y, iw - 140, 34, Y::Box, text);
            for (l, a) in [("Under your name", A::Shown), ("Group size", A::Label), ("Name in the list", A::Text(F::Title)), ("Discord app ID", A::Text(F::AppId))] {
                if a == A::Label && d.c[0] != 0 {
                    continue; // only "Playing" shows a group
                }
                v.push(node(A::Label, ix, y, 137, 34, plain, t(l)));
                match a {
                    A::Shown => v.push(right(a, y, t(d.display_names()[d.c[1]]))),
                    A::Label => {
                        v.push(node(A::Text(F::PartySize), ix + 140, y, 51, 34, Y::Edit, "2"));
                        v.push(node(A::Label, ix + 191, y, 22, 34, plain, " / "));
                        v.push(node(A::Text(F::PartyMax), ix + 213, y, 51, 34, Y::Edit, "5"));
                    }
                    _ => v.push(node(a, ix + 140, y, iw - 140, 34, Y::Edit, if a == A::Text(F::AppId) { t("Built in") } else { t("Automatic") })),
                }
                y += 39;
                if a == A::Shown {
                    v.push(node(A::Label, ix, y - 5, iw, 21, small, &s.member_text(&view)));
                    y += 21;
                }
            }
            y += 3;
            v.push(node(A::Duplicate, ix, y, 128, 34, Y::Box, t("Duplicate")));
            v.push(node(A::Delete, ix + 136, y, 128, 34, Y::Box, t("Delete")));
            y += 39;
            "More"
        }
    };
    v.push(node(A::Close, BX + BW - 42, 11, 34, 34, Y::Icon(Icon::Close), t("Close")));
    (title, v, y + 5)
}
/// Pictures to offer: those used before, then those uploaded to the Discord application.
fn gallery(s: &St) -> Vec<String> {
    let mut v: Vec<String> = s.cfg.images.iter().filter(|i| i.contains("://")).cloned().collect();
    v.extend(img::uploaded(St::app_id(&s.draft)).into_iter().map(|a| a.0));
    v
}
/// Height, in the window, of what the bubble points at.
fn target(s: &St, b: Bub) -> i32 {
    match b {
        Bub::Banner => CY + 76,
        Bub::Verb => AY + 21,
        Bub::Big => AY + 97,
        Bub::Small => AY + 139,
        Bub::Line(n) => AY + 55 + n as i32 * 27,
        Bub::Timer => timer_y(s) + 14,
        Bub::Btn => AY + 173 + 17 + (buttons(s).len() as i32 - 1).max(0) * 21,
        _ => 0,
    }
}
fn bubble_top(s: &St, ui: &Ui, h: i32) -> i32 {
    (target(s, ui.bub) - 97).min(H - 13 - h).max(CY)
}

/// Top of the box that says when the selected status shows.
const SY: i32 = 63;
/// The three states, in the order of `MODES`, and what they mean.
const MODE_TEXTS: [(&str, &str); 3] = [("On", "On Discord, next to the others that are on."), ("In turn", "One card, shared with the others in turn."), ("Off", "Not on Discord. Edit it in peace.")];
fn mode_height(s: &St) -> i32 {
    if s.draft.mode == Mode::Turn { 165 } else { 81 }
}
/// Everything that can be set about a status, with its present value.
fn overview(s: &St) -> Vec<(Bub, &'static str, String)> {
    let d = &s.draft;
    let or = |v: String, none: &str| if v.is_empty() { t(none).to_string() } else { v };
    let file = |f: F| or(d.t(f).split('?').next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string(), "None");
    let days: Vec<&str> = live::day_set(d.t(F::Days)).iter().zip(WEEK).filter(|x| *x.0).map(|x| t(&x.1[..3])).collect();
    let days = if days.len() == 7 { String::new() } else { days.join(" ") };
    let when = [d.t(F::Programs).to_string(), d.t(F::Hours).to_string(), days].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
    vec![
        (Bub::Verb, "Activity", t(TYPES[d.c[0]]).to_string()),
        (Bub::Big, "Picture", file(F::LargeKey)),
        (Bub::Small, "Small picture", file(F::SmallKey)),
        (Bub::Timer, "Timer", t(TIMES[d.c[2]]).to_string()),
        (Bub::Btn, "Buttons", or(buttons(s).join(", "), "None")),
        (Bub::When, "When it shows", or(when, "Any time")),
        (Bub::Extra, "More", String::new()),
    ]
}

/// Every control that should be there now, in the order Tab visits them.
fn scene(s: &St, ui: &Ui, wide: &dyn Fn(&str) -> i32) -> Vec<Node> {
    let mut v: Vec<Node> = Vec::new();
    let mut add = |a: A, x: i32, y: i32, w: i32, h: i32, style: Y, text: &str| v.push(Node { a, x, y, w, h, style, text: text.into(), value: String::new() });
    let fy = H - 13 - foot_height();
    let list = (s.cfg.profiles.len() as i32 * ROW).min((fy - 21 - 55) / ROW * ROW);
    add(A::List, 13, 21, 207, list, Y::List, t("Your statuses"));
    add(A::New, 13, 21 + list, 207, 42, Y::Text, t("New status"));
    // An update stays in sight until it is installed.
    if let Some(l) = update_label() {
        add(A::Update, 26, fy + 84, 181, 34, Y::Main, &l);
    }
    add(A::Power, 26, fy + 42, if ui.page { 181 } else { 139 }, 34, if s.on { Y::Box } else { Y::Main }, t(if s.on { "Pause" } else { "Resume" }));
    if ui.page {
        let dw = wide(t("Done")) + 34;
        add(A::Settings, W - 21 - dw, 21, dw, 34, Y::Main, t("Done"));
    } else {
        add(A::Settings, 173, fy + 42, 34, 34, Y::Icon(Icon::Sliders), t("Settings"));
    }
    if ui.page {
        for (x, y, _, _, rows) in group_boxes(s, ui) {
            for (i, (a, l, value)) in rows.into_iter().enumerate() {
                let style = if let A::Toggle(x) = a { Y::Switch(s.cfg.on(x)) } else { Y::Value };
                v.push(Node { a, x: x + 8, y: y + 29 + i as i32 * GROUP_ROW, w: 349 - 16, h: GROUP_ROW, style, text: t(l).into(), value });
            }
        }
        return v;
    }
    add(A::Banner, CX, CY, CW, 89, Y::Picture, t("Your banner"));
    add(A::Verb, AX + 8, AY + 8, AW - 16, 26, Y::Text, "");
    // The small picture comes first so that it lies on top of the big one.
    add(A::Small, AX + 89, AY + 118, 42, 42, Y::Picture, t("Small picture"));
    add(A::Big, AX + 13, AY + 42, 110, 110, Y::Picture, t("Picture"));
    for (i, f) in s.draft.lines().iter().enumerate() {
        let cue = if *f == F::Name { s.app_name() } else { t(["+ first line", "+ second line", "+ third line"][i]) };
        add(A::Line(i as u8), AX + 136, AY + 42 + i as i32 * 27, AW - 144, 27, Y::Edit, cue);
    }
    add(A::Timer, AX + 136, timer_y(s), AW - 144, 27, Y::Text, t("Timer"));
    let b = buttons(s);
    for i in 0..b.len().max(1) {
        add(A::Btn(i as u8), AX + 13, AY + 173 + i as i32 * 42, AW - 26, 34, Y::Box, b.get(i).map_or(t("+ add a button"), |b| b));
    }
    if ui.bub != Bub::No {
        let (_, nodes, h) = bubble(s, ui);
        let top = bubble_top(s, ui, h);
        v.extend(nodes.into_iter().map(|n| Node { y: n.y + top, ..n }));
        return v;
    }
    for (i, m) in MODES.iter().enumerate() {
        add(A::Show(i as u8), BX + 8 + i as i32 * 92, SY + 8, 90, 34, Y::Choice(s.draft.mode == *m), t(MODE_TEXTS[i].0));
    }
    if s.draft.mode == Mode::Turn {
        add(A::Less, BX + 13, SY + 86, 34, 34, Y::Icon(Icon::Minus), t("Less time"));
        add(A::Every, BX + 47, SY + 86, BW - 94, 34, Y::Edit, t("Time for each"));
        add(A::Longer, BX + BW - 47, SY + 86, 34, 34, Y::Icon(Icon::Plus), t("More time"));
        add(A::Toggle(T::Shuffle), BX + 8, SY + 124, BW - 16, GROUP_ROW, Y::Switch(s.cfg.on(T::Shuffle)), t("Random order"));
    }
    let y = SY + mode_height(s) + 13 + 8;
    for (i, (b, label, value)) in overview(s).into_iter().enumerate() {
        v.push(Node { a: A::Open(b), x: BX + 8, y: y + i as i32 * GROUP_ROW, w: BW - 16, h: GROUP_ROW, style: Y::Value, text: t(label).into(), value });
    }
    v
}
/// The page that covers everything when there is an update, until the user installs it or says "Later".
/// Gives its title, and whether there is still something to answer.
fn asking() -> Option<(String, bool)> {
    let ui = ui();
    match update::state() {
        _ if ui.later || ui.bub != Bub::No || ui.rec.is_some() => None,
        update::State::Available { version, .. } => Some((tf("PresenceLoop {0} is ready", &[&version]), true)),
        _ => update_label().map(|l| (l, false)),
    }
}
fn ask_scene(open: bool) -> Vec<Node> {
    if !open {
        return Vec::new();
    }
    let make = |a: A, y: i32, style: Y, text: &str| Node { a, x: (W - 262) / 2, y, w: 262, h: 42, style, text: text.into(), value: String::new() };
    vec![make(A::Update, 322, Y::Main, t("Update now")), make(A::Later, 372, Y::Box, t("Later"))]
}

// ---------------------------------------------------------------- state

thread_local! {
    static STATE: RefCell<Option<St>> = const { RefCell::new(None) };
    static UI: Cell<Ui> = const { Cell::new(Ui { page: false, bub: Bub::No, pics: 0, rec: None, later: false }) };
    static LOADING: Cell<bool> = const { Cell::new(false) };
    static SCALE: Cell<i32> = const { Cell::new(9600) };
    static DPI: Cell<i32> = const { Cell::new(96) };
    static FONTS: Cell<[isize; 5]> = const { Cell::new([0; 5]) };
    /// The control under the mouse, and in the list: row, zone and an ongoing drag.
    static HOT: Cell<usize> = const { Cell::new(usize::MAX) };
    static ROWHOT: Cell<(i32, bool)> = const { Cell::new((-1, false)) };
    static DRAG: Cell<Option<Drag>> = const { Cell::new(None) };
    static LISTPROC: Cell<isize> = const { Cell::new(0) };
    static PAL: Cell<Pal> = const { Cell::new(DARK) };
    /// Every control made so far, and which of them the window shows now.
    static CONTROLS: RefCell<Vec<(A, HWND)>> = const { RefCell::new(Vec::new()) };
    static NODES: RefCell<Vec<Node>> = const { RefCell::new(Vec::new()) };
    static MAIN: Cell<HWND> = const { Cell::new(null_mut()) };
    static TASKBAR: Cell<u32> = const { Cell::new(0) };
}

fn st<R>(f: impl FnOnce(&mut St) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}
fn ui() -> Ui {
    UI.with(|u| u.get())
}
fn ctl(a: A) -> HWND {
    CONTROLS.with(|c| c.borrow().iter().find(|c| c.0 == a).map_or(null_mut(), |c| c.1))
}
fn action(id: usize) -> Option<A> {
    CONTROLS.with(|c| c.borrow().get(id.wrapping_sub(FIRST_ID)).map(|c| c.0))
}
fn node(a: A) -> Option<Node> {
    NODES.with(|n| n.borrow().iter().find(|n| n.a == a).cloned())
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

// ---------------------------------------------------------------- drawing

#[derive(Clone, Copy)]
struct Pal { bg: u32, side: u32, panel: u32, card: u32, hover: u32, line: u32, text: u32, dim: u32, accent: u32, dark: bool }
const DARK: Pal = Pal { bg: 0x161616, side: 0x0F0F0F, panel: 0x202020, card: 0x2C2C2C, hover: 0x3A3A3A, line: 0x5A5A5A, text: 0xF2F2F2, dim: 0xB0B0B0, accent: 0x6FC795, dark: true };
const LIGHT: Pal = Pal { bg: 0xEDEDED, side: 0xE2E2E2, panel: 0xFAFAFA, card: 0xEFEFEF, hover: 0xD6D6D6, line: 0xA8A8A8, text: 0x161616, dim: 0x595959, accent: 0x6FC795, dark: false };
/// Bubbles are light in both themes, which sets them apart and suits Windows' own date boxes.
const PAPER: Pal = Pal { bg: 0xF6F6F6, side: 0xF6F6F6, panel: 0xF6F6F6, card: 0xE6E6E6, hover: 0xD8D8D8, line: 0x8A8A8A, text: 0x161616, dim: 0x595959, accent: 0x161616, dark: false };
const AMBER: u32 = 0xD9A021;
const RED: u32 = 0xE0525E;

const BODY: usize = 0;
const BOLD: usize = 1;
const SMALL: usize = 2;
const TITLE: usize = 3;
const BIG: usize = 4;

/// Black or white, whichever reads better on `c`.
fn on_colour(c: u32) -> u32 {
    if (c >> 16 & 255) * 3 + (c >> 8 & 255) * 6 + (c & 255) > 1350 { 0x161616 } else { 0xFFFFFF }
}
/// The accent colour for text: brighter on dark, darker on light.
fn accent_ink(p: &Pal) -> u32 {
    let f = |s: u32| {
        let v = p.accent >> s & 255;
        (if p.dark { v + (255 - v) / 4 } else { v * 9 / 20 }) << s
    };
    f(16) | f(8) | f(0)
}
/// Is this control part of the bubble?
fn in_bubble(n: &Node) -> bool {
    n.x >= BX && ui().bub != Bub::No && !ui().page
}
/// The box at the bottom of the sidebar.
fn foot(p: &Pal) -> u32 {
    if p.dark { 0x1C1C1C } else { p.panel }
}
fn behind(n: &Node, p: &Pal) -> u32 {
    match n.a {
        A::List | A::New => p.side,
        A::Power | A::Update => foot(p),
        A::Settings if !ui().page => foot(p),
        A::Show(_) | A::Open(_) | A::Less | A::Every | A::Longer => p.panel,
        A::Banner => p.panel,
        A::Verb | A::Small | A::Big | A::Line(_) | A::Timer | A::Btn(_) => p.card,
        A::Toggle(_) | A::Set(_) | A::Idle | A::Refresh | A::Key(_) | A::Import | A::Folder => p.panel,
        _ if in_bubble(n) => PAPER.bg,
        _ => p.bg,
    }
}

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

/// The picture for `key`, unless the user switched pictures off.
fn picture(app: &str, key: &str) -> Got {
    if st(|s| s.cfg.on(T::Pictures)).unwrap_or(false) { img::find(app, key) } else { Got::Failed }
}
/// A picture, or what to show in its place.
fn draw_picture(c: &mut Canvas, r: RECT, rad: f32, app: &str, key: &str, p: &Pal, hot: bool) {
    let u = unit();
    match picture(app, key) {
        Got::Ready(pic, _) => c.picture(r, rad, &pic, if hot { 215 } else { 256 }),
        got => {
            c.round(r, rad, if hot { p.line } else { p.hover });
            let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
            if key.is_empty() {
                c.icon(Icon::Plus, cx, cy, u * 1.2, p.text);
            } else if r.right - r.left > px(60) {
                let short = key.rsplit('/').next().unwrap_or(key).split('?').next().unwrap_or("");
                let s = if matches!(got, Got::Loading) { t("Loading...") } else { short };
                text(c.dc, s, RECT { left: r.left + px(5), right: r.right - px(5), ..r }, SMALL, p.text, LINE | DT_CENTER);
            }
        }
    }
}

fn paint(h: HWND) {
    // SAFETY: no arguments.
    let focus = unsafe { GetFocus() };
    let p = PAL.with(|p| p.get());
    let ui = ui();
    struct Seen { line: (String, Tone), problems: Vec<String>, end: i32, title: String, mode: usize, mode_h: i32, rows: i32, groups: Vec<(i32, i32, i32, &'static str)>, bubble: Option<(&'static str, i32, i32, i32)> }
    let Some(v) = st(|s| {
        let view = live::build(&s.draft, &s.ctx(s.draft.uid));
        let b = (ui.bub != Bub::No && !ui.page).then(|| {
            let (title, _, h) = bubble(s, &ui);
            (title, bubble_top(s, &ui, h), h, target(s, ui.bub))
        });
        Seen { line: s.status_line(), problems: s.problems(&view.warnings), end: card_end(s), title: s.draft.title().to_string(), mode_h: mode_height(s), rows: overview(s).len() as i32,
            mode: MODES.iter().position(|m| *m == s.draft.mode).unwrap_or(2),
            groups: if ui.page { group_boxes(s, &ui).into_iter().map(|g| (g.0, g.1, g.2, g.3)).collect() } else { vec![] }, bubble: b }
    }) else {
        // SAFETY: tells Windows the area is handled, so it doesn't ask again in a loop.
        unsafe { ValidateRect(h, null()) };
        return;
    };
    // SAFETY: normal WM_PAINT.
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let screen = BeginPaint(h, &mut ps);
        if let Some(mut c) = Canvas::new(screen, ps.rcPaint) {
            let u = unit();
            c.fill(rc(0, 0, W + 50, H + 50), p.bg);
            if let Some((title, _)) = asking() {
                text(c.dc, &title, rc(89, 212, W - 178, 42), BIG, p.text, LINE | DT_CENTER);
                text(c.dc, t("It takes a few seconds. Your statuses stay as they are."), rc(89, 258, W - 178, 42), BODY, p.dim, DT_WORDBREAK | DT_CENTER);
                c.show();
                drop(c);
                EndPaint(h, &ps);
                return;
            }
            c.fill(rc(0, 0, SIDE, H + 50), p.side);
            let fy = H - 13 - foot_height();
            c.round(rc(13, fy, 207, foot_height()), 13.0 * u, foot(&p));
            let dot = match v.line.1 { Tone::Off => p.line, Tone::Good => p.accent, Tone::Wait => AMBER, Tone::Bad => RED };
            c.dot(30.0 * u, (fy + 25) as f32 * u, 4.0 * u, dot);
            text(c.dc, &v.line.0, rc(42, fy + 8, 170, 34), SMALL, p.text, LINE);
            if ui.page {
                text(c.dc, t("Settings"), rc(SIDE + 21, 21, 300, 34), BIG, p.text, LINE);
                for (x, y, gh, title) in &v.groups {
                    c.round(rc(*x, *y, 349, *gh), 13.0 * u, p.panel);
                    text(c.dc, t(title), rc(x + 13, y + 8, 320, 21), SMALL, p.dim, LINE);
                }
                let state = match update::state() {
                    update::State::Current => tf("Version {0}, up to date", &[update::VERSION]),
                    update::State::Failed(_) => tf("Version {0}, couldn't check for updates", &[update::VERSION]),
                    _ => tf("Version {0}", &[update::VERSION]),
                };
                text(c.dc, &state, rc(SIDE + 34, H - 47, 400, 34), SMALL, p.dim, LINE);
            } else {
                draw_profile(&mut c, &p, v.end, &v.problems);
                if let Some((title, top, bh, at)) = v.bubble {
                    // The pointer: a square on its corner, half hidden by the bubble.
                    let r = 11.0 * u;
                    let (x, y) = (px(BX) as f32, px(at) as f32);
                    if at > 0 {
                        c.diamond(x + 2.0 * u, y, r, PAPER.bg);
                    }
                    c.round(rc(BX, top, BW, bh), 13.0 * u, PAPER.bg);
                    text(c.dc, t(title), rc(BX + 13, top + 11, BW - 60, 34), TITLE, PAPER.text, LINE);
                } else {
                    text(c.dc, &v.title, rc(BX + 13, CY, BW - 26, 34), TITLE, p.text, LINE);
                    c.round(rc(BX, SY, BW, v.mode_h), 13.0 * u, p.panel);
                    text(c.dc, t(MODE_TEXTS[v.mode].1), rc(BX + 13, SY + 46, BW - 26, 34), SMALL, p.dim, DT_WORDBREAK);
                    if v.mode == 1 {
                        c.round(rc(BX + 13, SY + 86, BW - 26, 34), 8.0 * u, p.card);
                    }
                    c.round(rc(BX, SY + v.mode_h + 13, BW, v.rows * GROUP_ROW + 16), 13.0 * u, p.panel);
                }
            }
            NODES.with(|n| for n in n.borrow().iter() {
                let on = ctl(n.a) == focus && !focus.is_null();
                match n.style {
                    Y::Edit if in_bubble(n) => c.boxed(rc(n.x, n.y, n.w, n.h), 8.0 * u, 0xFFFFFF, if on { PAPER.text } else { PAPER.line }, if on { 1.6 * u } else { u.max(1.0) }),
                    Y::Edit => {
                        let open = matches!((n.a, ui.bub), (A::Line(a), Bub::Line(b)) if a == b);
                        if on || open {
                            c.round(rc(n.x, n.y, n.w, n.h), 5.0 * u, p.hover);
                        }
                    }
                    Y::Label { bold, dim, wrap } => {
                        let q = if in_bubble(n) { PAPER } else { p };
                        text(c.dc, &n.text, rc(n.x, n.y, n.w, n.h), if bold { BOLD } else if dim { SMALL } else { BODY }, if dim { q.dim } else { q.text }, if wrap { DT_WORDBREAK } else { LINE });
                    }
                    _ => {}
                }
            });
            c.show();
        }
        EndPaint(h, &ps);
    }
}

fn draw_profile(c: &mut Canvas, p: &Pal, end: i32, problems: &[String]) {
    let u = unit();
    let user = rpc::user();
    c.round(rc(CX, CY, CW, CH), 13.0 * u, p.panel);
    draw_face(c, p, (0, 0));
    let (name, sub) = match &user { Some(u) => (u.name.as_str(), u.username.as_str()), None => (t("Your profile"), t("Open Discord to see it here")) };
    text(c.dc, name, rc(CX + 118, CY + 95, CW - 131, 26), TITLE, p.text, LINE);
    text(c.dc, sub, rc(CX + 118, CY + 119, CW - 131, 21), SMALL, p.dim, LINE);
    c.round(rc(AX, AY, AW, end - AY), 8.0 * u, p.card);

    text(c.dc, t("Click your card to type on it."), rc(AX, CY + CH - 42, AW, 34), SMALL, p.dim, LINE | DT_CENTER);
    let limit = px(CY + CH - 42);
    let mut ny = px(end + 13);
    for m in problems {
        let r = RECT { left: px(AX + 13), right: px(AX + AW), top: ny, bottom: limit };
        let mh = measure(c.dc, m, r, SMALL, DT_WORDBREAK).1;
        if ny + mh > limit {
            break;
        }
        c.round(RECT { left: px(AX), right: px(AX + 3), top: ny, bottom: ny + mh }, 2.0 * u, AMBER);
        text(c.dc, m, r, SMALL, p.text, DT_WORDBREAK);
        ny += mh + px(8);
    }
}

/// The profile picture and the ornament around it. It lies over the edge of the banner, which is a window of
/// its own, so both draw it; `off` is where the banner starts, in pixels.
fn draw_face(c: &mut Canvas, p: &Pal, off: (i32, i32)) {
    let u = unit();
    let at = |x: i32, y: i32, w: i32, h: i32| {
        let r = rc(x, y, w, h);
        RECT { left: r.left - off.0, right: r.right - off.0, top: r.top - off.1, bottom: r.bottom - off.1 }
    };
    let user = rpc::user();
    let (x, y) = ((CX + 59) as f32 * u - off.0 as f32, (CY + 93) as f32 * u - off.1 as f32);
    c.dot(x, y, 43.0 * u, p.panel);
    match user.as_ref().and_then(|u| u.picture()).map(|a| picture("", &a)) {
        Some(Got::Ready(pic, _)) => c.picture(at(CX + 21, CY + 55, 76, 76), 38.0 * u, &pic, 256),
        _ => {
            c.dot(x, y, 38.0 * u, p.card);
            let first: String = user.as_ref().map_or("?", |u| &u.name).chars().take(1).collect::<String>().to_uppercase();
            text(c.dc, &first, at(CX + 21, CY + 55, 76, 76), BIG, p.text, LINE | DT_CENTER);
        }
    }
    if let Some(Got::Ready(o, _)) = user.as_ref().and_then(|u| u.ornament()).map(|o| picture("", &o)) {
        c.picture(at(CX + 13, CY + 47, 92, 92), 0.0, &o, 256);
    }
}

/// The banner: the user's own once they asked for it, otherwise a soft blur of the profile picture.
fn draw_banner(c: &mut Canvas, r: RECT, p: &Pal) {
    let u = unit();
    // Taller than its place, so that only the top corners look round.
    let r = RECT { bottom: r.bottom + px(13), ..r };
    let own = st(|s| s.cfg.g[G::Banner as usize].trim().to_string()).unwrap_or_default();
    let colour = own.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok());
    if let Some(n) = colour {
        c.round(r, 13.0 * u, n);
    } else if let (false, Got::Ready(pic, _)) = (own.is_empty(), picture("", &own)) {
        // The part that is cut off below must not shift the picture.
        c.picture(r, 13.0 * u, &pic, 256);
    } else if let Some(Got::Ready(_, soft)) = rpc::user().and_then(|u| u.picture()).map(|a| picture("", &a)) {
        c.picture(r, 13.0 * u, &soft, 170);
    } else {
        c.round(r, 13.0 * u, p.hover);
    }
}

/// The timer line of the card, as Discord shows it.
fn draw_timer(c: &mut Canvas, r: RECT, v: &View, now: i64, p: &Pal) {
    let u = unit();
    let ink = accent_ink(p);
    let r = RECT { left: r.left + px(5), ..r };
    match (v.start, v.end) {
        (Some(a), Some(b)) if v.kind == 1 || v.kind == 2 => {
            let len = (b - a).max(1);
            let done = (now - a).clamp(0, len);
            let (l, e) = (clock(done), clock(len));
            let (lw, ew) = (measure(c.dc, &l, r, SMALL, DT_SINGLELINE).0, measure(c.dc, &e, r, SMALL, DT_SINGLELINE).0);
            text(c.dc, &l, r, SMALL, p.dim, LINE);
            text(c.dc, &e, RECT { left: r.right - ew - px(3), ..r }, SMALL, p.dim, LINE);
            let mid = (r.top + r.bottom) / 2;
            let bar = RECT { left: r.left + lw + px(8), right: r.right - ew - px(11), top: mid - px(1), bottom: mid + px(2) };
            c.round(bar, 2.0 * u, p.line);
            c.round(RECT { right: bar.left + ((bar.right - bar.left) as i64 * done / len) as i32, ..bar }, 2.0 * u, p.text);
        }
        (_, Some(b)) => text(c.dc, &format!("⌛ {}", clock(b - now)), r, BODY, ink, LINE),
        (Some(a), None) => text(c.dc, &format!("{} {}", ["🎮", "♫", "📺", "🎮"][v.kind.min(3)], clock(now - a)), r, BODY, ink, LINE),
        _ => text(c.dc, t("+ timer"), r, BODY, p.dim, LINE),
    }
}

fn options(x: S) -> Vec<&'static str> {
    match x {
        S::Theme => THEMES.to_vec(),
        S::Accent => ACCENTS.iter().map(|a| a.0).collect(),
        S::Scale => SCALES.iter().map(|a| a.0).collect(),
        S::Pipe => PIPES.to_vec(),
        S::Lang => std::iter::once("Automatic").chain(lang::NAMES).collect(),
    }
}

fn draw_switch(c: &mut Canvas, right: i32, mid: i32, on: bool, p: &Pal) {
    let u = unit();
    let r = RECT { left: right - px(34), right, top: mid - px(10), bottom: mid - px(10) + px(20) };
    c.round(r, 10.0 * u, if on { p.accent } else { p.line });
    let cy = (r.top + r.bottom) as f32 / 2.0;
    c.dot(if on { r.right as f32 - 10.0 * u } else { r.left as f32 + 10.0 * u }, cy, 7.0 * u, if on { on_colour(p.accent) } else { p.bg });
}

fn draw_row(c: &mut Canvas, r: RECT, n: usize, selected: bool, focused: bool, p: &Pal) {
    c.fill(r, p.side);
    let u = unit();
    let Some(Some((row, turn))) = st(|s| {
        // How far the current turn has got, from 0 to 1.
        let turn = (s.rotating() && !(s.hold && s.sel == s.turn)).then(|| 1.0 - ((s.turn_next - sys::now_ms()) as f32 / s.rotate_ms() as f32).clamp(0.0, 1.0));
        s.row(n).map(|r| (r, turn))
    }) else { return };
    let (hot, on_switch) = ROWHOT.with(|h| h.get());
    let hot = hot == n as i32;
    let drag = DRAG.with(|d| d.get()).filter(|d| d.on);
    let area = RECT { bottom: r.bottom - px(3), ..r };
    let mid = (area.top + area.bottom) / 2;
    let back = if selected { if p.dark { 0x262626 } else { p.panel } } else if hot && drag.is_none() { if p.dark { 0x1C1C1C } else { p.card } } else { p.side };
    if back != p.side {
        c.boxed(area, 13.0 * u, back, if focused { p.text } else { back }, 1.6 * u);
    }
    let bar = turn.filter(|_| row.live && row.turn);
    let lift = if bar.is_some() { px(2) } else { 0 };
    let pr = RECT { left: r.left + px(8), right: r.left + px(8 + 42), top: mid - px(21) - lift, bottom: mid + px(21) - lift };
    if row.image.is_empty() {
        c.round(pr, 8.0 * u, if selected { p.hover } else { p.card });
        let first: String = row.title.chars().take(1).collect::<String>().to_uppercase();
        text(c.dc, &first, pr, BOLD, p.dim, LINE | DT_CENTER);
    } else {
        draw_picture(c, pr, 8.0 * u, &row.app, &row.image, p, false);
    }
    let (on, right) = (row.mode != Mode::Off, r.right - px(8));
    let sw = RECT { left: right - px(30), right, top: mid - px(9) - lift, bottom: mid + px(9) - lift };
    let back = if on { p.accent } else if hot && on_switch { p.dim } else { p.line };
    c.round(sw, 9.0 * u, back);
    c.dot(if on { right as f32 - 9.0 * u } else { sw.left as f32 + 9.0 * u }, (sw.top + sw.bottom) as f32 / 2.0, 6.0 * u, if on { on_colour(p.accent) } else { p.bg });
    let tr = RECT { left: pr.right + px(11), right: r.right - px(44), top: mid - px(21) - lift, bottom: mid - lift };
    text(c.dc, &row.title, tr, if selected { BOLD } else { BODY }, p.text, DT_SINGLELINE | DT_BOTTOM);
    text(c.dc, &row.sub, RECT { top: mid + px(2) - lift, bottom: mid + px(20) - lift, ..tr }, SMALL, if row.live { accent_ink(p) } else { p.dim }, DT_SINGLELINE);
    if let Some(v) = bar {
        let b = RECT { left: r.left + px(8), right: r.right - px(8), top: area.bottom - px(6), bottom: area.bottom - px(3) };
        c.round(b, 2.0 * u, p.hover);
        c.round(RECT { right: b.left + ((b.right - b.left) as f32 * v) as i32, ..b }, 2.0 * u, p.accent);
    }
    if let Some(d) = drag {
        let y = if d.to == n { Some(r.top) } else if d.to == n + 1 && row.last { Some(r.bottom - px(3)) } else { None };
        if let Some(y) = y {
            c.round(RECT { left: r.left + px(5), right: r.right - px(5), top: y, bottom: y + px(3) }, 2.0 * u, p.accent);
        }
    }
}

fn draw_item(d: &DRAWITEMSTRUCT) {
    let Some(a) = action(d.CtlID as usize) else { return };
    let Some(n) = node(a) else { return };
    let r = d.rcItem;
    let Some(mut cv) = Canvas::new(d.hDC, r) else { return };
    let c = &mut cv;
    let u = unit();
    let page = PAL.with(|p| p.get());
    let p = if in_bubble(&n) { PAPER } else { page };
    let hot = HOT.with(|h| h.get()) == d.CtlID as usize - FIRST_ID;
    let focused = d.itemState & ODS_FOCUS != 0 && d.itemState & 0x200 == 0; // 0x200: keyboard cues hidden
    let down = d.itemState & ODS_SELECTED != 0;
    let lit = hot || down;
    let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
    let mid = (r.top + r.bottom) / 2;
    let back = behind(&n, &page);
    c.fill(r, back);
    let inset = |v: i32| RECT { left: r.left + px(v), right: r.right - px(v), ..r };
    let edge = |inside: u32| if focused { p.text } else { inside };
    match n.style {
        Y::List => draw_row(c, r, d.itemID as usize, down, d.itemState & ODS_FOCUS != 0, &p),
        Y::Text => {
            let open = matches!((a, ui().bub), (A::Verb, Bub::Verb) | (A::Timer, Bub::Timer));
            let inside = if open || lit { p.hover } else { back };
            c.boxed(r, 5.0 * u, inside, edge(inside), 1.6 * u);
            match a {
                A::Timer => {
                    if let Some((v, now)) = st(|s| { let c = s.ctx(s.draft.uid); (live::build(&s.draft, &c), c.now_ms) }) {
                        draw_timer(c, r, &v, now, &p);
                    }
                }
                A::Verb => {
                    let s = st(|s| {
                        let name = live::expand(s.draft.t(F::Name), &s.ctx(s.draft.uid));
                        if s.draft.c[0] == 0 { t(TYPES[0]).to_string() } else { format!("{} {}", t(TYPES[s.draft.c[0]]), if name.is_empty() { s.app_name() } else { &name }) }
                    }).unwrap_or_default();
                    text(c.dc, &s, inset(5), BOLD, p.text, LINE);
                }
                _ => {
                    c.icon(Icon::Plus, r.left as f32 + 16.0 * u, cy, u, p.dim);
                    text(c.dc, &n.text, RECT { left: r.left + px(34), ..r }, BODY, p.dim, LINE);
                }
            }
        }
        Y::Box | Y::Main => {
            let main = n.style == Y::Main;
            let open = matches!((a, ui().bub), (A::Btn(_), Bub::Btn));
            let base = if main { p.text } else if back == p.card { p.hover } else { p.card };
            let inside = if main { base } else if lit || open { p.line } else { base };
            let ink = if main { p.bg } else if inside == p.line && !p.dark { 0xFFFFFF } else { p.text };
            c.boxed(r, 8.0 * u, inside, if focused { p.accent } else { inside }, 2.0 * u);
            let tr = inset(8);
            let dim = matches!(a, A::Btn(_)) && st(|s| buttons(s).is_empty()).unwrap_or(false);
            text(c.dc, &n.text, tr, if main { BOLD } else { BODY }, if dim && p.dark { p.dim } else { ink }, LINE | DT_CENTER);
        }
        Y::Choice(on) => {
            let inside = if on { p.text } else if lit { p.hover } else { back };
            c.boxed(r, 8.0 * u, inside, edge(inside), 1.6 * u);
            let mode = matches!(a, A::Show(_));
            text(c.dc, &n.text, inset(if mode { 3 } else { 13 }), BODY, if on { p.bg } else { p.text }, LINE | if mode { DT_CENTER } else { 0 });
        }
        Y::Day(on) => {
            c.dot(cx, cy, 17.0 * u, if focused { p.dim } else if on { p.text } else if lit { p.hover } else { p.card });
            if focused {
                c.dot(cx, cy, 15.0 * u, if on { p.text } else { p.card });
            }
            let first: String = if let A::Day(i) = a { t(&WEEK[i as usize][..3]).chars().take(1).collect::<String>().to_uppercase() } else { String::new() };
            text(c.dc, &first, r, BODY, if on { p.bg } else { p.text }, LINE | DT_CENTER);
        }
        Y::Switch(on) => {
            if lit {
                c.round(r, 8.0 * u, p.card);
            }
            let pad = 5;
            text(c.dc, &n.text, RECT { left: r.left + px(pad), right: r.right - px(47), ..r }, BODY, p.text, LINE);
            let right = r.right - px(pad + 3);
            if focused {
                let ring = RECT { left: right - px(37), right: right + px(3), top: mid - px(13), bottom: mid + px(13) };
                c.boxed(ring, 13.0 * u, back, p.text, 1.6 * u);
            }
            draw_switch(c, right, mid, on, &p);
        }
        Y::Value if n.value.is_empty() => {
            c.round(r, 8.0 * u, if lit { p.card } else { back });
            text(c.dc, &n.text, inset(5), BODY, p.text, LINE);
            c.icon(Icon::Right, r.right as f32 - 16.0 * u, cy, u, p.dim);
        }
        Y::Value => {
            if lit {
                c.round(r, 8.0 * u, p.card);
            }
            let w = measure(c.dc, &n.value, r, BODY, DT_SINGLELINE).0.min(px(150));
            let accent = a == A::Set(S::Accent);
            let b = RECT { left: r.right - px(5 + 16) - w - if accent { px(16) } else { 0 }, right: r.right - px(5), top: mid - px(14), bottom: mid + px(14) };
            text(c.dc, &n.text, RECT { left: r.left + px(5), right: b.left - px(5), ..r }, BODY, p.text, LINE);
            let inside = if lit { p.hover } else { p.card };
            c.boxed(b, 5.0 * u, inside, edge(inside), 1.6 * u);
            if accent {
                c.dot(b.left as f32 + 13.0 * u, cy, 5.0 * u, p.accent);
            }
            text(c.dc, &n.value, RECT { right: b.right - px(8), left: b.right - px(8) - w, ..b }, BODY, p.text, LINE | DT_RIGHT);
        }
        Y::Icon(i) => {
            let inside = if lit { p.hover } else if matches!(a, A::Less | A::Longer) { p.card } else { back };
            c.boxed(r, 8.0 * u, inside, edge(inside), 1.6 * u);
            c.icon(i, cx, cy, u, p.text);
        }
        Y::Picture => {
            let Some((app, big, small)) = st(|s| (St::app_id(&s.draft).to_string(), s.draft.t(F::LargeKey).to_string(), s.draft.t(F::SmallKey).to_string())) else { return };
            let which = ui().bub;
            match a {
                A::Banner => {
                    draw_banner(c, r, &p);
                    draw_face(c, &p, (px(CX), px(CY)));
                    if lit || which == Bub::Banner {
                        c.dot(r.right as f32 - 26.0 * u, r.top as f32 + 26.0 * u, 14.0 * u, p.bg);
                        c.icon(Icon::Pencil, r.right as f32 - 26.0 * u, r.top as f32 + 26.0 * u, u, p.text);
                    }
                }
                A::Small => {
                    let open = which == Bub::Small || focused;
                    c.dot(cx, cy, 21.0 * u, if open { p.text } else { p.card });
                    let i = 4;
                    draw_picture(c, RECT { left: r.left + px(i), right: r.right - px(i), top: r.top + px(i), bottom: r.bottom - px(i) }, 17.0 * u, &app, &small, &p, lit);
                }
                _ => {
                    let key = if a == A::Big { &big } else { &n.text };
                    // Behind a see-through picture: the colour of the card, where it will end up.
                    let under = |c: &mut Canvas, r: RECT, rad: f32| if a != A::Big { c.round(r, rad, page.card) };
                    let ring = if a == A::Big { which == Bub::Big } else { *key == if which == Bub::Small { small.clone() } else { big.clone() } };
                    if ring || focused {
                        c.round(r, 8.0 * u, p.text);
                        let i = 3;
                        let inner = RECT { left: r.left + px(i), right: r.right - px(i), top: r.top + px(i), bottom: r.bottom - px(i) };
                        c.round(inner, 6.0 * u, back);
                        under(c, inner, 6.0 * u);
                        draw_picture(c, inner, 6.0 * u, &app, key, &p, lit);
                    } else {
                        under(c, r, 8.0 * u);
                        draw_picture(c, r, 8.0 * u, &app, key, &p, lit);
                    }
                    // Without a picture, Discord shows the application's icon.
                    if a == A::Big && key.is_empty() && st(|s| s.cfg.on(T::Pictures)).unwrap_or(false) {
                        let icon = img::app(&app).icon;
                        if let (false, Got::Ready(i, _)) = (icon.is_empty(), picture("", &icon)) {
                            let r = if ring || focused { RECT { left: r.left + px(3), right: r.right - px(3), top: r.top + px(3), bottom: r.bottom - px(3) } } else { r };
                            c.picture(r, 8.0 * u, &i, if lit { 215 } else { 256 });
                        }
                    }
                    // Taking a picture out of the list; those uploaded to a Discord app aren't ours to remove.
                    if a != A::Big && (lit || focused) && key.contains("://") {
                        let (x, y) = (r.right as f32 - 14.0 * u, r.top as f32 + 14.0 * u);
                        c.dot(x, y, 11.0 * u, 0xFFFFFF);
                        c.dot(x, y, 10.0 * u, 0x1C1C1C);
                        c.icon(Icon::Close, x, y, u * 0.9, 0xFFFFFF);
                    }
                }
            }
        }
        _ => {}
    }
    c.show();
}

// ---------------------------------------------------------------- making the window match the scene

/// Creates, moves, shows and hides controls until they match `scene`, then refreshes their texts.
fn layout() {
    let h = main_wnd();
    let ui = ui();
    // SAFETY: a DC for measuring, released below.
    let dc = unsafe { GetDC(h) };
    let wide_of = |s: &str| (measure(dc, s, rc(0, 0, 500, 34), BODY, DT_SINGLELINE).0 as f32 / unit()).ceil() as i32;
    // The names of the user's own Discord applications.
    for id in st(|s| if s.cfg.on(T::Pictures) { s.unnamed() } else { Vec::new() }).unwrap_or_default() {
        let name = img::app(&id).name;
        if !name.is_empty() {
            st(|s| s.names.push((id, name)));
        }
    }
    let nodes = if let Some((_, open)) = asking() { Some(ask_scene(open)) } else { st(|s| scene(s, &ui, &wide_of)) };
    // SAFETY: from GetDC above.
    unsafe { ReleaseDC(h, dc) };
    let Some(nodes) = nodes else { return };
    let old = NODES.with(|n| n.replace(nodes.clone()));
    let same_order = old.len() == nodes.len() && old.iter().zip(&nodes).all(|(a, b)| a.a == b.a);
    let mut after: HWND = HWND_TOP;
    for n in &nodes {
        if n.a == A::Label {
            continue;
        }
        let mut c = ctl(n.a);
        let fresh = c.is_null();
        if fresh {
            c = create(n);
        }
        let before = old.iter().find(|o| o.a == n.a);
        let moved = fresh || before.map_or(true, |o| (o.x, o.y, o.w, o.h) != (n.x, n.y, n.w, n.h));
        // SAFETY: our own child windows.
        unsafe {
            if moved || !same_order {
                place(n, c, after);
            }
            if before.map_or(true, |o| o.text != n.text) && !matches!(n.style, Y::Edit | Y::Date) {
                let label = if n.value.is_empty() { n.text.clone() } else { format!("{}: {}", n.text, n.value) };
                SetWindowTextW(c, wide(&label).as_ptr()); // for screen readers
            }
            if before != Some(n) || !matches!(n.style, Y::Edit | Y::Date) {
                InvalidateRect(c, null(), 0);
            }
        }
        after = c;
    }
    let gone: Vec<HWND> = CONTROLS.with(|c| c.borrow().iter().filter(|c| old.iter().any(|o| o.a == c.0) && !nodes.iter().any(|n| n.a == c.0)).map(|c| c.1).collect());
    for c in gone {
        // SAFETY: as above. The focus must not stay on a control nobody can see.
        unsafe {
            if GetFocus() == c {
                SetFocus(h);
            }
            ShowWindow(c, SW_HIDE);
        }
    }
    sync_list();
    sync_texts();
    invalidate(None);
}

/// # Safety
/// `c` must be the control made for `n`.
unsafe fn place(n: &Node, c: HWND, after: HWND) {
    let mut r = rc(n.x, n.y, n.w, n.h);
    if n.style == Y::Edit {
        // The text box sits inside the box we draw, vertically centred on one line of text.
        let line = px(20);
        let pad = if matches!(n.a, A::Line(_)) { px(4) } else { px(9) };
        let top = r.top + (r.bottom - r.top - line) / 2;
        r = RECT { left: r.left + pad, right: r.right - pad, top, bottom: top + line };
    }
    SetWindowPos(c, after, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOCOPYBITS);
    if n.a == A::Small {
        SetWindowRgn(c, CreateEllipticRgn(0, 0, r.right - r.left + 1, r.bottom - r.top + 1), 0);
    }
}

fn create(n: &Node) -> HWND {
    let (class, style) = match n.style {
        Y::Edit => (w!("EDIT"), ES_AUTOHSCROLL as u32 | if n.a == A::Every { ES_CENTER as u32 } else { 0 }),
        Y::List => (w!("LISTBOX"), WS_VSCROLL | (LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32),
        Y::Date => (w!("SysDateTimePick32"), match n.a { A::Date(D::From | D::To) => DTS_TIMEFORMAT | DTS_UPDOWN, _ => DTS_SHOWNONE }),
        _ => (w!("BUTTON"), BS_OWNERDRAW as u32),
    };
    let i = CONTROLS.with(|c| c.borrow().len());
    // SAFETY: standard window classes; the strings outlive the calls.
    unsafe {
        let c = CreateWindowExW(0, class, w!(""), WS_CHILD | WS_TABSTOP | WS_CLIPSIBLINGS | style, 0, 0, 10, 10, main_wnd(), (FIRST_ID + i) as HMENU, GetModuleHandleW(null()), null());
        CONTROLS.with(|v| v.borrow_mut().push((n.a, c)));
        match n.style {
            Y::Edit => {
                let cue = wide(&n.text);
                SendMessageW(c, EM_SETCUEBANNER, 1, cue.as_ptr() as isize);
                SendMessageW(c, EM_SETLIMITTEXT, 1000, 0);
            }
            Y::Date => {
                let f = if matches!(n.a, A::Date(D::From | D::To)) { w!("HH':'mm") } else { w!("yyyy'-'MM'-'dd  HH':'mm") };
                SendMessageW(c, DTM_SETFORMATW, 0, f as isize);
            }
            Y::List => {
                LISTPROC.with(|p| p.set(SetWindowLongPtrW(c, GWLP_WNDPROC, listproc as usize as isize)));
                dress(c, n.a);
            }
            _ => {}
        }
        SendMessageW(c, WM_SETFONT, font(if n.a == A::Line(0) { BOLD } else { BODY }) as usize, 0);
        c
    }
}
/// The parts of the list that depend on theme and size.
unsafe fn dress(c: HWND, a: A) {
    if a == A::List {
        // Rounded down, or a pixel too many would bring up a scroll bar.
        SendMessageW(c, LB_SETITEMHEIGHT, 0, (ROW as f32 * unit() + 0.01) as isize);
        if let Some(f) = sys::system_fn("uxtheme.dll", b"SetWindowTheme\0".as_ptr()) {
            let f: unsafe extern "system" fn(HWND, *const u16, *const u16) -> i32 = std::mem::transmute(f);
            f(c, if PAL.with(|p| p.get()).dark { w!("DarkMode_Explorer") } else { w!("Explorer") }, null());
        }
    }
}

fn set_text(c: HWND, s: &str) {
    if get_text(c) == s {
        return;
    }
    let t = wide(s);
    LOADING.with(|l| l.set(true));
    // SAFETY: NUL-terminated text for our own control.
    unsafe { SetWindowTextW(c, t.as_ptr()) };
    LOADING.with(|l| l.set(false));
}
/// What each text box should hold. On the card, live text shows its value until it is being edited.
fn sync_texts() {
    let ui = ui();
    // SAFETY: no arguments.
    let focus = unsafe { GetFocus() };
    let nodes: Vec<A> = NODES.with(|n| n.borrow().iter().filter(|n| matches!(n.style, Y::Edit | Y::Date)).map(|n| n.a).collect());
    for a in nodes {
        let c = ctl(a);
        let want = st(|s| match a {
            A::Line(i) => {
                let f = *s.draft.lines().get(i as usize)?;
                let raw = s.draft.f[f as usize].clone();
                if ui.bub == Bub::Line(i) {
                    return Some(raw);
                }
                let v = live::build(&s.draft, &s.ctx(s.draft.uid));
                let shown = live::expand(raw.trim(), &s.ctx(s.draft.uid));
                if shown.is_empty() {
                    // Our own hint: the one Windows draws is too dark to read on a dark card.
                    return NODES.with(|n| n.borrow().iter().find(|n| n.a == a).map(|n| n.text.clone()));
                }
                Some(match v.party { Some((a, b)) if f == F::State && !shown.is_empty() => format!("{shown} {}", tf("({0} of {1})", &[&a.to_string(), &b.to_string()])), _ => shown })
            }
            A::Text(f) => Some(s.draft.f[f as usize].clone()),
            A::BannerLink => Some(s.cfg.g[G::Banner as usize].clone()),
            A::Every if c != focus => Some(tf("{0} each", &[&show_span(s.rotate_ms() as u64 / 1000)])),
            _ => None,
        }).flatten();
        if let Some(w) = want {
            set_text(c, &w);
        }
        if let (A::Date(d), true) = (a, c != focus) {
            let v = st(|s| match d {
                D::Start => live::parse_date(s.draft.t(F::Start)),
                D::End => live::parse_date(s.draft.t(F::End)),
                D::From => range(s.draft.t(F::Hours)).map(|r| r.0),
                D::To => range(s.draft.t(F::Hours)).map(|r| r.1),
            }).flatten();
            // SAFETY: the struct lives through the call.
            unsafe {
                let l = v.unwrap_or_default();
                let mut t: SYSTEMTIME = std::mem::zeroed();
                (t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute) = (l.y as u16, l.mo as u16, l.d as u16, l.h as u16, l.mi as u16);
                LOADING.with(|l| l.set(true));
                SendMessageW(c, DTM_SETSYSTEMTIME, if v.is_some() { 0 } else { 1 }, &t as *const _ as isize);
                LOADING.with(|l| l.set(false));
            }
        }
    }
}
/// Puts the statuses into the list box, which only needs their names for screen readers.
fn sync_list() {
    thread_local!(static SHOWN: RefCell<(isize, Vec<String>)> = const { RefCell::new((0, Vec::new())) });
    let Some((names, sel)) = st(|s| (s.cfg.profiles.iter().map(|p| if p.uid == s.sel { s.draft.title().to_string() } else { p.title().to_string() }).collect::<Vec<_>>(), s.index(s.sel))) else { return };
    let l = ctl(A::List);
    let same = SHOWN.with(|s| s.borrow().0 == l as isize && s.borrow().1 == names);
    // SAFETY: standard list box messages with NUL-terminated texts.
    unsafe {
        if !same {
            let top = SendMessageW(l, LB_GETTOPINDEX, 0, 0);
            SendMessageW(l, WM_SETREDRAW, 0, 0);
            SendMessageW(l, LB_RESETCONTENT, 0, 0);
            for n in &names {
                SendMessageW(l, LB_ADDSTRING, 0, wide(n).as_ptr() as isize);
            }
            SendMessageW(l, LB_SETTOPINDEX, top as usize, 0);
            SendMessageW(l, WM_SETREDRAW, 1, 0);
            SHOWN.with(|s| *s.borrow_mut() = (l as isize, names));
        }
        if SendMessageW(l, LB_GETCURSEL, 0, 0) != sel as isize {
            SendMessageW(l, LB_SETCURSEL, sel, 0);
        }
        InvalidateRect(l, null(), 1);
    }
}

/// Opens a bubble, or closes it with `Bub::No`.
fn open_bubble(b: Bub) {
    if ui().bub == b {
        return;
    }
    UI.with(|u| u.set(Ui { bub: b, pics: 0, page: false, rec: None, ..u.get() }));
    // SAFETY: our own windows. A line left with the focus wouldn't open its bubble when clicked again.
    unsafe {
        let on = action(GetDlgCtrlID(GetFocus()) as usize);
        if b == Bub::No && matches!(on, Some(A::Line(_))) {
            SetFocus(main_wnd());
        }
        for i in 0..3 {
            InvalidateRect(ctl(A::Line(i)), null(), 1);
        }
    }
    st(|s| s.set_hold(b != Bub::No));
    apply();
}
/// Saves the changes made so far and lets Discord know.
fn apply() {
    // SAFETY: a timer on our own window.
    unsafe { KillTimer(main_wnd(), TIMER_APPLY) };
    st(|s| s.apply());
    layout();
    evaluate();
}
fn change(f: impl FnOnce(&mut St)) {
    st(f);
    apply();
}

// ---------------------------------------------------------------- the list of statuses

#[derive(Clone, Copy)]
struct Drag { from: usize, y: i32, on: bool, to: usize }

fn redraw_list() {
    // SAFETY: our own child window.
    unsafe { InvalidateRect(ctl(A::List), null(), 0) };
}
fn set_rowhot(v: (i32, bool)) {
    if ROWHOT.with(|h| h.replace(v)) != v {
        redraw_list();
    }
}

/// Edits another status, without showing it yet.
fn select_row(n: usize) {
    UI.with(|u| u.set(Ui { bub: Bub::No, page: false, pics: 0, rec: None, ..u.get() }));
    st(|s| {
        s.hold = false;
        s.select_row(n);
    });
    layout();
    evaluate();
}
fn set_mode(n: usize, m: Mode) {
    st(|s| s.set_mode(n, m));
    evaluate();
    layout();
}
fn flip_row(n: usize) {
    st(|s| s.flip_row(n));
    evaluate();
    layout();
}
fn selected() -> usize {
    st(|s| s.index(s.sel)).unwrap_or(0)
}
fn move_row(from: usize, to: usize) {
    st(|s| s.move_row(from, to));
    layout();
}
fn duplicate() {
    st(|s| s.duplicate());
    layout();
}
fn delete_selected() {
    let Some((n, title)) = st(|s| (s.cfg.profiles.len(), s.draft.title().to_string())) else { return };
    if n < 2 {
        message(t("This is your only status. Add another one before deleting it."), MB_ICONINFORMATION);
        return;
    }
    if message(&tf("Delete \"{0}\"? This can't be undone.", &[&title]), MB_ICONWARNING | MB_OKCANCEL | MB_DEFBUTTON2) != IDOK {
        return;
    }
    open_bubble(Bub::No);
    st(|s| s.delete());
    layout();
    evaluate();
}
fn rename() {
    open_bubble(Bub::Extra);
    // SAFETY: our own text box.
    unsafe {
        SetFocus(ctl(A::Text(F::Title)));
        SendMessageW(ctl(A::Text(F::Title)), EM_SETSEL, 0, -1);
    }
}
fn new_profile() {
    open_bubble(Bub::No);
    UI.with(|u| u.set(Ui { page: false, ..u.get() }));
    st(|s| s.new_profile());
    layout();
    evaluate();
    // SAFETY: our own text box; focusing it opens its bubble.
    unsafe { SetFocus(ctl(A::Line(0))) };
}
fn import_dialog() {
    if let Some(p) = file_dialog(File::Import, "") {
        import(&p);
    }
}
fn row_menu(at: Option<HWND>) {
    let Some((i, n, mode, title)) = st(|s| (s.index(s.sel), s.cfg.profiles.len(), s.draft.mode, s.draft.title().to_string())) else { return };
    let mut items: Vec<Item> = MODES.iter().zip(MODE_TEXTS).enumerate().map(|(k, (m, x))| Item { checked: mode == *m, ..item(t(x.0), 10 + k) }).collect();
    let more = [("Show only this one", "", 1, true), ("", "", 0, true), ("Rename", "\tF2", 3, true), ("Duplicate", "\tCtrl+D", 4, true), ("Move up", "\tAlt+Up", 5, i > 0),
        ("Move down", "\tAlt+Down", 6, i + 1 < n), ("Export...", "", 7, true), ("", "", 0, true), ("Delete", "\tDel", 8, n > 1)];
    items.extend(more.iter().map(|(x, key, id, on)| Item { off: !on, ..item(&if x.is_empty() { String::new() } else { format!("{}{key}", t(x)) }, *id) }));
    match menu(&items, at) {
        Some(1) => {
            st(|s| s.show_only(i));
            evaluate();
            layout();
        }
        Some(3) => rename(),
        Some(4) => duplicate(),
        Some(5) => move_row(i, i - 1),
        Some(6) => move_row(i, i + 2),
        Some(7) => {
            if let Some(p) = file_dialog(File::Export, &title) {
                let mut out = String::new();
                st(|s| write_profile(&mut out, &s.draft));
                if let Err(e) = std::fs::write(&p, out) {
                    message(&tf("Couldn't save the file: {0}", &[&e.to_string()]), MB_ICONWARNING);
                }
            }
        }
        Some(8) => delete_selected(),
        Some(k) if k >= 10 => set_mode(i, MODES[(k - 10) % 3]),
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
    // The row under the mouse, and whether it is over the switch.
    let hit = || {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        let n = top() + y.div_euclid(row_h());
        if y < 0 || y >= r.bottom || x < 0 || x >= r.right || n >= count() {
            return (-1, false);
        }
        (n, x >= r.right - px(44))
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
                if !d.on && (y - d.y).abs() > px(8) {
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
            set_rowhot((-1, false));
            return 0;
        }
        WM_MOUSEWHEEL => {
            let r = next();
            redraw_list();
            return r;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetFocus(h);
            let (n, on_switch) = hit();
            if n >= 0 && on_switch {
                flip_row(n as usize);
            } else if n >= 0 {
                SetCapture(h);
                DRAG.with(|d| d.set(Some(Drag { from: n as usize, y, on: false, to: n as usize })));
            }
            return 0;
        }
        WM_LBUTTONUP => {
            let d = DRAG.with(|d| d.take());
            if GetCapture() == h {
                ReleaseCapture();
            }
            match d {
                Some(d) if d.on => move_row(d.from, d.to),
                Some(d) => select_row(d.from),
                None => {}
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
            if wp == VK_SPACE as usize {
                flip_row(selected());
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

/// Colours, fonts and positions.
fn apply_look(h: HWND) {
    let (theme, accent, scale, top) = st(|s| {
        (s.cfg.s[0], ACCENTS[s.cfg.s[1]].1, SCALES[s.cfg.s[2]].1, s.cfg.on(T::TopMost))
    }).unwrap_or((1, ACCENTS[8].1, 100, false));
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
        FONTS.with(|f| f.set([mk(14, 400), mk(14, 600), mk(12, 400), mk(17, 600), mk(21, 600)]));
        let r = rc(0, 0, W, H);
        SetWindowPos(h, if top { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, r.right + fw, r.bottom + fh, SWP_NOMOVE | SWP_NOACTIVATE);
        for (a, c) in CONTROLS.with(|c| c.borrow().clone()) {
            SendMessageW(c, WM_SETFONT, font(if a == A::Line(0) { BOLD } else { BODY }) as usize, 0);
            dress(c, a);
        }
    }
    NODES.with(|n| n.borrow_mut().clear()); // everything has to be placed again
    layout();
}

/// Text of the update button, or None when there is nothing to offer.
fn update_label() -> Option<String> {
    match update::state() {
        update::State::Available { version, .. } => Some(tf("Update to {0}", &[&version])),
        update::State::Downloading => Some(t("Updating...").into()),
        update::State::Installed => Some(t("Restarting...").into()),
        _ => None,
    }
}
thread_local!(static ASKED: Cell<bool> = const { Cell::new(false) });
fn check_updates() {
    let h = main_wnd() as usize;
    // SAFETY: posting to a window that may be gone by then is harmless.
    update::check(move || unsafe { PostMessageW(h as HWND, MSG_UPDATE, 0, 0); });
}
fn install_update() {
    let h = main_wnd() as usize;
    // SAFETY: as above.
    update::install(move || unsafe { PostMessageW(h as HWND, MSG_UPDATE, 1, 0); });
    layout();
}
/// A check or an installation finished.
fn update_done(installing: bool) {
    match update::state() {
        update::State::Available { version, .. } => {
            // The window does the asking: it opens by itself right after launch, but doesn't get in the way later on.
            // SAFETY: plain query on our own window.
            if st(|s| sys::now_ms() - s.started_ms < 900_000).unwrap_or(false) && !ASKED.with(|a| a.replace(true)) {
                show_window();
            } else if unsafe { IsWindowVisible(main_wnd()) == 0 } {
                balloon(&tf("PresenceLoop {0} is available", &[&version]), t("Click here to update. It takes a few seconds."));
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
        // Often there is no network yet right after the computer starts.
        update::State::Failed(_) if !installing => {
            // SAFETY: a timer on our own window.
            unsafe { SetTimer(main_wnd(), TIMER_UPDATE, 600_000, None) };
        }
        update::State::Failed(e) => {
            if message(&format!("{}\n\n{}", t(&e), t("Open the download page instead?")), MB_ICONWARNING | MB_YESNO) == IDYES {
                open(update::PAGE);
            }
        }
        _ => {}
    }
    layout();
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

fn get_text(h: HWND) -> String {
    // SAFETY: buffer size matches what we pass.
    unsafe {
        let n = GetWindowTextLengthW(h).max(0) as usize;
        let mut b = vec![0u16; n + 1];
        let n = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&b[..n.min(b.len())])
    }
}

const TIMER_TICK: usize = 1;
const TIMER_PREVIEW: usize = 2;
/// Runs only while the mouse is over a button, to notice it leaving.
const TIMER_HOT: usize = 3;
const TIMER_UPDATE: usize = 4;
/// Runs once, shortly after the last key press in a text box.
const TIMER_APPLY: usize = 5;
const MSG_RPC: u32 = WM_APP + 1;
const MSG_TRAY: u32 = WM_APP + 2;
const MSG_UPDATE: u32 = WM_APP + 3;
const MSG_PICTURE: u32 = WM_APP + 4;
const MSG_REBUILD: u32 = WM_APP + 5;
const MSG_LOGIN: u32 = WM_APP + 6;

/// Re-decides what to show and sets the next wake-up. No timer runs when nothing can change.
fn evaluate() {
    let next = st(|s| s.evaluate()).flatten();
    // SAFETY: timers belong to our window.
    unsafe {
        match next {
            Some(ms) => { SetTimer(main_wnd(), TIMER_TICK, ms as u32, None); }
            None => { KillTimer(main_wnd(), TIMER_TICK); }
        }
        if IsWindowVisible(main_wnd()) != 0 {
            layout();
        }
    }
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
    for (id, which) in [(1, G::HotkeyToggle), (2, G::HotkeyNext)] {
        let k = g[which as usize].trim();
        // SAFETY: hotkeys are registered to our own window.
        unsafe {
            UnregisterHotKey(main_wnd(), id);
            if !k.is_empty() {
                match live::parse_hotkey(k) {
                    Some((m, v)) if RegisterHotKey(main_wnd(), id, m | MOD_NOREPEAT, v) != 0 => {}
                    Some(_) => bad = Some(tf("Another app already uses {0}.", &[k])),
                    None => bad = Some(tf("\"{0}\" isn't a shortcut. Try Ctrl+Alt+H.", &[k])),
                }
            }
        }
    }
    st(|s| s.note = bad);
}
fn show_window() {
    let h = main_wnd();
    // SAFETY: plain query on our own window.
    if unsafe { IsWindowVisible(h) == 0 } {
        // Opening the window brings the question about an update back.
        UI.with(|u| u.set(Ui { later: false, ..u.get() }));
        let last = CHECKED.with(|c| c.get());
        if last > 0 && sys::now_ms() - last > 1_800_000 {
            schedule_updates(true);
        }
    }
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
fn pick(list: &[String], current: usize, at: HWND) -> Option<usize> {
    let items: Vec<Item> = list.iter().enumerate().map(|(i, t)| Item { checked: i == current, ..item(t, i + 1) }).collect();
    menu(&items, Some(at)).map(|i| i - 1)
}
fn toggle(on: Option<bool>) {
    st(|s| {
        s.on = on.unwrap_or(!s.on);
        s.note = None;
    });
    evaluate();
}
fn next_profile() {
    st(|s| s.next_profile());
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
            .enumerate().map(|(i, p)| Item { checked: p.mode != Mode::Off, ..item(p.title(), 1000 + i) }).collect();
        (v, s.on)
    }) else { return };
    items.push(item("", 0));
    items.push(item(t(if on { "Pause" } else { "Resume" }), 1));
    items.push(item(t("Next status"), 2));
    items.push(item(t("Open PresenceLoop"), 3));
    if let Some(l) = update_label() {
        items.push(item(&l, 5));
    }
    items.push(item("", 0));
    items.push(item(t("Quit"), 4));
    match menu(&items, None) {
        Some(1) => toggle(None),
        Some(2) => next_profile(),
        Some(3) => show_window(),
        Some(4) => quit(),
        Some(5) => install_update(),
        Some(n) if n >= 1000 => flip_row(n - 1000),
        _ => {}
    }
}

enum File { Import, Export, Program }
fn file_dialog(what: File, name: &str) -> Option<PathBuf> {
    let save = matches!(what, File::Export);
    let mut buf = vec![0u16; 4096];
    if save {
        let safe: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(80).collect();
        for (a, b) in buf.iter_mut().take(200).zip(safe.encode_utf16()) {
            *a = b;
        }
    }
    let filter = match what {
        File::Export => w!("PresenceLoop (*.tpp)\0*.tpp\0"),
        File::Import => w!("PresenceLoop, CustomRP (*.tpp, *.crp)\0*.tpp;*.crp;*.ini\0*.*\0*.*\0"),
        File::Program => w!("*.exe\0*.exe\0"),
    };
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
    let data = std::fs::metadata(path).ok().filter(|m| m.is_file() && m.len() < 4 << 20).and_then(|_| std::fs::read(path).ok());
    let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    if !data.map_or(false, |b| st(|s| s.import(&String::from_utf8_lossy(&b), &name)).unwrap_or(false)) {
        message(t("That file isn't a PresenceLoop or CustomRP status."), MB_ICONWARNING);
    }
    layout();
}
fn open(target: &str) {
    let t = wide(target);
    // SAFETY: `target` is always our own fixed address or our own settings folder.
    unsafe { ShellExecuteW(main_wnd(), w!("open"), t.as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

fn date_text(l: &SYSTEMTIME) -> String {
    format!("{:04}-{:02}-{:02} {:02}:{:02}", l.wYear, l.wMonth, l.wDay, l.wHour, l.wMinute)
}
fn date_changed(d: D, set: bool, l: &SYSTEMTIME) {
    st(|s| match d {
        D::Start => s.draft.set(F::Start, &if set { date_text(l) } else { String::new() }),
        D::End => {
            // Ticking the box offers an hour from now; the present would already be over.
            let l = if s.draft.t(F::End).is_empty() { SYSTEMTIME { wHour: (l.wHour + 1).min(23), wMinute: if l.wHour == 23 { 59 } else { l.wMinute }, ..*l } } else { *l };
            s.draft.set(F::End, &if set { date_text(&l) } else { String::new() })
        }
        D::From | D::To => {
            let now = s.draft.t(F::Hours).to_string();
            let (a, b) = now.split_once('-').unwrap_or(("00:00", "24:00"));
            let v = format!("{:02}:{:02}", l.wHour, l.wMinute);
            let v = if d == D::From { format!("{v}-{}", b.trim()) } else { format!("{}-{v}", a.trim()) };
            s.draft.set(F::Hours, &v);
        }
    });
    soon();
}
/// Applies the changes once the user stops typing.
fn soon() {
    // SAFETY: a timer on our own window.
    unsafe { SetTimer(main_wnd(), TIMER_APPLY, 800, None) };
    for a in [A::Verb, A::Big, A::Small, A::Timer, A::List] {
        // SAFETY: our own child windows.
        unsafe { InvalidateRect(ctl(a), null(), 0) };
    }
    layout();
}
/// Types `s` into the line of the card that is being edited, at the cursor.
fn type_text(s: &str) {
    let Bub::Line(i) = ui().bub else { return };
    let c = ctl(A::Line(i));
    let s = wide(s);
    // SAFETY: NUL-terminated text for our own text box.
    unsafe {
        SetFocus(c);
        SendMessageW(c, EM_REPLACESEL, 1, s.as_ptr() as isize);
    }
}
fn program_menu(at: HWND) {
    let Some(now) = st(|s| s.draft.t(F::Programs).to_string()) else { return };
    let mut chosen: Vec<String> = live::program_list(&now).collect();
    let open = sys::windowed_programs();
    let mut items: Vec<Item> = open.iter().map(|(title, exe)| {
        let title: String = title.chars().take(50).collect();
        Item { checked: chosen.contains(exe), ..item(&format!("{title}\t{exe}"), 0) }
    }).collect();
    let more: Vec<String> = chosen.iter().filter(|c| !open.iter().any(|o| o.1 == **c)).cloned().collect();
    items.extend(more.iter().map(|m| Item { checked: true, ..item(m, 0) }));
    for (i, x) in items.iter_mut().enumerate() {
        x.id = i + 1;
    }
    let n = items.len();
    if n > 0 {
        items.push(item("", 0));
    }
    items.push(item(t("Another app..."), n + 1));
    items.push(item(t("None"), n + 2));
    let pick = match menu(&items, Some(at)) {
        Some(i) if i <= n => open.get(i - 1).map(|o| o.1.clone()).unwrap_or_else(|| more[i - 1 - open.len()].clone()),
        Some(i) if i == n + 1 => match file_dialog(File::Program, "").and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_lowercase())) {
            Some(f) => f,
            None => return,
        },
        Some(_) => return change(|s| s.draft.set(F::Programs, "")),
        None => return,
    };
    match chosen.iter().position(|c| *c == pick) {
        Some(i) => { chosen.remove(i); }
        None => chosen.push(pick),
    }
    change(|s| s.draft.set(F::Programs, &chosen.join(", ")));
}

fn clicked(a: A) {
    let at = ctl(a);
    match a {
        A::New => new_profile(),
        A::Toggle(x) => {
            st(|s| {
                s.flip(x);
                if x == T::Startup && !startup(&s.instance, s.cfg.on(x)) {
                    s.cfg.t[x as usize] = false;
                    s.note = Some(t("Windows didn't allow changing the startup entry.").into());
                }
                s.save();
            });
            if x == T::Updates {
                schedule_updates(true);
            }
            if x == T::TopMost {
                apply_look(main_wnd());
            }
            evaluate();
        }
        A::Less | A::Longer => {
            st(|s| {
                let to = step_every(s.rotate_ms() as u64 / 1000, a == A::Longer);
                s.set_every(to);
            });
            evaluate();
        }
        A::Settings => {
            let page = !ui().page;
            open_bubble(Bub::No);
            UI.with(|u| u.set(Ui { page, rec: None, ..u.get() }));
            layout();
        }
        A::Power => toggle(None),
        A::Show(i) => set_mode(selected(), MODES[i as usize % 3]),
        A::Open(b) => open_bubble(b),
        A::Update => {
            open_bubble(Bub::No);
            UI.with(|u| u.set(Ui { later: false, rec: None, ..u.get() }));
            install_update();
        }
        A::Later => {
            UI.with(|u| u.set(Ui { later: true, ..u.get() }));
            layout();
        }
        A::Banner => open_bubble(Bub::Banner),
        A::Login => login(),
        A::Verb => open_bubble(Bub::Verb),
        A::Big => open_bubble(Bub::Big),
        A::Small => open_bubble(Bub::Small),
        A::Timer => open_bubble(Bub::Timer),
        A::Btn(_) => {
            open_bubble(Bub::Btn);
            // SAFETY: our own text box.
            unsafe { SetFocus(ctl(A::Text(F::B1Text))) };
        }
        A::Close => open_bubble(Bub::No),
        A::PicPage(on) => {
            let pages = st(|s| gallery(s).len().div_ceil(9).max(1)).unwrap_or(1);
            UI.with(|u| u.set(Ui { pics: (u.get().pics + if on { 1 } else { pages - 1 }) % pages, ..u.get() }));
            layout();
        }
        A::Pic(_) if on_cross(at) => forget_picture(a),
        A::Pic(_) | A::RemovePic => {
            let key = if a == A::RemovePic { String::new() } else { node(a).map(|n| n.text).unwrap_or_default() };
            let f = if ui().bub == Bub::Small { F::SmallKey } else { F::LargeKey };
            change(|s| s.draft.set(f, &key));
        }
        A::Symbol(i) => type_text(SYMBOLS[i as usize % 12]),
        A::Live => {
            let items: Vec<Item> = live::TOKENS.iter().enumerate().map(|(i, (k, d))| item(&format!("{}\t{k}", t(d)), i + 1)).collect();
            if let Some(n) = menu(&items, Some(at)) {
                type_text(live::TOKENS[n - 1].0);
            }
        }
        A::Kind(k) => change(|s| s.draft.c[0] = k as usize),
        A::Time(k) => change(|s| {
            s.draft.c[2] = k as usize;
            let l = sys::local_now();
            if k == 5 && s.draft.t(F::Start).is_empty() && s.draft.t(F::End).is_empty() {
                s.draft.set(F::Start, &format!("{:04}-{:02}-{:02} {:02}:{:02}", l.y, l.mo, l.d, l.h, l.mi));
            }
            if (k == 6 || k == 7) && s.draft.t(F::Minutes).is_empty() {
                s.draft.set(F::Minutes, "60");
            }
            if k == 8 && s.draft.t(F::Elapsed).is_empty() {
                s.draft.set(F::Elapsed, "99:59:59");
            }
        }),
        A::Preset(m) => change(|s| s.draft.set(F::Minutes, &m.to_string())),
        A::Program => program_menu(at),
        A::Hours(on) => change(|s| s.draft.set(F::Hours, if on { "09:00-17:00" } else { "" })),
        A::Day(i) => change(|s| {
            let d = live::flip_day(s.draft.t(F::Days), i as usize);
            s.draft.set(F::Days, &d);
        }),
        A::Shown => {
            let list: Vec<String> = st(|s| s.draft.display_names()).unwrap_or(DISPLAYS).iter().map(|d| t(d).to_string()).collect();
            if let Some(n) = pick(&list, st(|s| s.draft.c[1]).unwrap_or(0), at) {
                change(|s| s.draft.c[1] = n);
            }
        }
        A::Duplicate => duplicate(),
        A::Delete => delete_selected(),
        A::Set(x) => {
            let list: Vec<String> = options(x).into_iter().map(|o| t(o).to_string()).collect();
            if let Some(n) = pick(&list, st(|s| s.cfg.s[x as usize]).unwrap_or(0), at) {
                st(|s| {
                    s.cfg.s[x as usize] = n;
                    s.save();
                });
                match x {
                    S::Pipe => evaluate(),
                    S::Lang => {
                        lang::choose(n);
                        // SAFETY: posted, because this control is still busy with the click.
                        unsafe { PostMessageW(main_wnd(), MSG_REBUILD, 0, 0) };
                    }
                    _ => apply_look(main_wnd()),
                }
            }
        }
        A::Idle => {
            let list: Vec<String> = IDLE.iter().map(|m| if *m == 0 { t("Never").to_string() } else { tf("After {0} min", &[&m.to_string()]) }).collect();
            let now = st(|s| s.cfg.number(G::IdleMinutes, 0, 0, 100_000)).unwrap_or(0) as u32;
            if let Some(n) = pick(&list, IDLE.iter().position(|m| *m == now).unwrap_or(usize::MAX), at) {
                change(|s| s.cfg.g[G::IdleMinutes as usize] = if IDLE[n] == 0 { String::new() } else { IDLE[n].to_string() });
            }
        }
        A::Refresh => {
            let list: Vec<String> = REFRESH.iter().map(|m| tf("Every {0} s", &[&m.to_string()])).collect();
            let now = st(|s| s.refresh_ms() / 1000).unwrap_or(30) as u32;
            if let Some(n) = pick(&list, REFRESH.iter().position(|m| *m == now).unwrap_or(usize::MAX), at) {
                change(|s| s.cfg.g[G::RefreshSecs as usize] = REFRESH[n].to_string());
            }
        }
        A::Key(g) => {
            UI.with(|u| u.set(Ui { rec: if u.get().rec == Some(g) { None } else { Some(g) }, ..u.get() }));
            layout();
        }
        A::Import => import_dialog(),
        A::Folder => {
            if let Some(p) = st(|s| { s.save(); s.path.parent().map(|p| p.to_string_lossy().into_owned()) }).flatten() {
                open(&p);
            }
        }
        A::List | A::Every | A::Line(_) | A::Text(_) | A::BannerLink | A::Date(_) | A::Label => {}
    }
}

/// Is the mouse on the little cross of this picture?
fn on_cross(h: HWND) -> bool {
    // SAFETY: plain queries about our own window.
    unsafe {
        let (mut pt, mut r) = (std::mem::zeroed::<POINT>(), std::mem::zeroed::<RECT>());
        GetCursorPos(&mut pt);
        GetWindowRect(h, &mut r);
        pt.x >= r.right - px(28) && pt.x < r.right && pt.y >= r.top && pt.y < r.top + px(28)
    }
}
/// Takes a picture out of the picker. Statuses that use it keep it.
fn forget_picture(a: A) {
    let Some(key) = node(a).map(|n| n.text).filter(|k| k.contains("://")) else { return };
    st(|s| {
        s.cfg.forget_image(&key);
        s.save();
    });
    layout();
}

/// Asks Discord for the real banner; see account.rs.
fn login() {
    let Some((url, l)) = account::begin() else {
        message(t("Another program is in the way. Try again in a moment."), MB_ICONWARNING);
        return;
    };
    open(&url);
    let h = main_wnd() as usize;
    std::thread::spawn(move || {
        let r = account::finish(&l);
        if let Ok(mut g) = LOGIN.lock() {
            *g = Some(r);
        }
        // SAFETY: posting to a window that may be gone by then is harmless.
        unsafe { PostMessageW(h as HWND, MSG_LOGIN, 0, 0) };
    });
}
static LOGIN: std::sync::Mutex<Option<Result<Option<String>, String>>> = std::sync::Mutex::new(None);
fn login_done() {
    match LOGIN.lock().ok().and_then(|mut g| g.take()) {
        Some(Ok(Some(b))) => {
            if b.is_empty() {
                message(t("Your Discord profile has no banner."), MB_ICONINFORMATION);
            } else {
                change(|s| s.cfg.g[G::Banner as usize] = b);
            }
            show_window();
        }
        Some(Err(e)) => { message(t(&e), MB_ICONWARNING); }
        _ => {}
    }
}

/// A key pressed while a shortcut is being chosen. Escape gives up, Delete removes the shortcut.
fn record(g: G, key: u16) {
    if [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].contains(&key) {
        return;
    }
    let mut text = Some(String::new());
    if key == VK_ESCAPE {
        text = None;
    } else if key != VK_DELETE && key != VK_BACK {
        // SAFETY: only reads the keyboard state of the message being handled.
        let held = |k: u16| unsafe { GetKeyState(k as i32) < 0 };
        let mut s = String::new();
        for (k, name) in [(VK_CONTROL, "Ctrl+"), (VK_MENU, "Alt+"), (VK_SHIFT, "Shift+"), (VK_LWIN, "Win+")] {
            if held(k) {
                s.push_str(name);
            }
        }
        match key {
            0x30..=0x39 | 0x41..=0x5A => s.push(key as u8 as char),
            0x70..=0x87 => s.push_str(&format!("F{}", key - 0x6F)),
            _ => return,
        }
        if live::parse_hotkey(&s).is_none() {
            return; // a letter alone would be taken away from every other app
        }
        text = Some(s);
    }
    UI.with(|u| u.set(Ui { rec: None, ..u.get() }));
    if let Some(s) = text {
        st(|st| {
            st.cfg.g[g as usize] = s;
            st.save();
        });
        hotkeys();
    }
    layout();
}

thread_local!(static CHECKED: Cell<i64> = const { Cell::new(0) });
/// Looks once now (or shortly after launch) and then every six hours, but only while the setting is on.
fn schedule_updates(now: bool) {
    let on = st(|s| s.cfg.on(T::Updates)).unwrap_or(false);
    // SAFETY: a timer on our own window.
    unsafe {
        if !on {
            KillTimer(main_wnd(), TIMER_UPDATE);
        } else if now {
            check_updates();
            CHECKED.with(|c| c.set(sys::now_ms()));
            SetTimer(main_wnd(), TIMER_UPDATE, 6 * 3_600_000, None);
        } else {
            SetTimer(main_wnd(), TIMER_UPDATE, 3_000, None);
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
            if let Some(a) = action(c.wrapping_add(FIRST_ID)) {
                InvalidateRect(ctl(a), null(), 0);
            }
        }
        if i == usize::MAX { KillTimer(main_wnd(), TIMER_HOT); } else { SetTimer(main_wnd(), TIMER_HOT, 100, None); }
    }
}

fn edited(a: A) {
    if LOADING.with(|l| l.get()) {
        return;
    }
    let v = get_text(ctl(a));
    match a {
        A::Line(i) => st(|s| if let Some(&f) = s.draft.lines().get(i as usize) { s.draft.f[f as usize] = v }),
        A::BannerLink => st(|s| s.cfg.g[G::Banner as usize] = v),
        A::Text(f) => st(|s| s.draft.f[f as usize] = v),
        _ => return,
    };
    soon();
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
                    if let Some(i) = s.cfg.profiles.iter().position(|p| p.title().to_lowercase() == name) {
                        s.show_only(i);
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
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let p = PAL.with(|p| p.get());
            let dc = wp as HDC;
            let n = action(GetDlgCtrlID(lp as HWND) as usize).and_then(node);
            let (ink, back) = match n {
                Some(n) if in_bubble(&n) => (PAPER.text, 0xFFFFFF),
                Some(Node { a: A::Line(i), .. }) => (if ui().bub != Bub::Line(i) && st(|s| s.draft.lines().get(i as usize).map_or(true, |&f| s.draft.t(f).is_empty())).unwrap_or(false) { p.dim } else { p.text }, if ui().bub == Bub::Line(i) || GetFocus() == lp as HWND { p.hover } else { p.card }),
                Some(Node { a: A::Every, .. }) => (p.text, p.card),
                _ => (p.text, p.side),
            };
            SetTextColor(dc, bgr(ink));
            SetBkColor(dc, bgr(back));
            brush(dc, back) as LRESULT
        }
        WM_COMMAND => {
            let (id, code) = (wp & 0xFFFF, (wp >> 16) as u32 & 0xFFFF);
            let Some(a) = action(id) else { return 0 };
            let edit = matches!(a, A::Line(_) | A::Text(_) | A::Every | A::BannerLink);
            match code {
                // Arrow keys; the mouse is handled in listproc.
                LBN_SELCHANGE if a == A::List => select_row(SendMessageW(ctl(a), LB_GETCURSEL, 0, 0).max(0) as usize),
                EN_CHANGE if edit => edited(a),
                EN_SETFOCUS if edit => match a {
                    A::Line(i) => open_bubble(Bub::Line(i)),
                    A::Every => {
                        set_text(ctl(a), &st(|s| show_span(s.rotate_ms() as u64 / 1000)).unwrap_or_default());
                        SendMessageW(ctl(a), EM_SETSEL, 0, -1);
                    }
                    _ => {
                        // A link is replaced as a whole. Posted, because the click that brought the focus still moves the cursor.
                        if matches!(a, A::BannerLink | A::Text(F::LargeKey | F::SmallKey | F::LargeUrl | F::SmallUrl | F::DetailsUrl | F::StateUrl | F::B1Url | F::B2Url | F::AppId)) {
                            PostMessageW(ctl(a), EM_SETSEL, 0, -1);
                        }
                        invalidate(None)
                    }
                },
                EN_KILLFOCUS if edit => {
                    if a == A::Every {
                        if let Some(v) = parse_span(&get_text(ctl(a))) {
                            st(|s| s.set_every(v));
                        }
                        // The box shows its own wording again once the focus has really left.
                        PostMessageW(h, MSG_PICTURE, 0, 0);
                        evaluate();
                    }
                    invalidate(None);
                }
                BN_CLICKED if !edit && !matches!(a, A::List | A::Date(_)) => clicked(a),
                _ => {}
            }
            0
        }
        WM_NOTIFY => {
            let n = &*(lp as *const NMHDR);
            if let (Some(A::Date(d)), DTN_DATETIMECHANGE, false) = (action(n.idFrom), n.code, LOADING.with(|l| l.get())) {
                let c = &*(lp as *const NMDATETIMECHANGE);
                date_changed(d, c.dwFlags == GDT_VALID, &c.st);
            }
            0
        }
        WM_LBUTTONDOWN => {
            SetFocus(h);
            // A click between two controls of the bubble leaves it open.
            let (x, y) = ((lp & 0xFFFF) as i32, (lp >> 16 & 0xFFFF) as i32);
            let u = ui();
            let inside = st(|s| {
                let bh = bubble(s, &u).2;
                let top = bubble_top(s, &u, bh);
                x >= px(BX) && x < px(BX + BW) && y >= px(top) && y < px(top + bh)
            }).unwrap_or(false);
            if u.bub == Bub::No || !inside {
                open_bubble(Bub::No);
            }
            0
        }
        MSG_PICTURE => {
            if IsWindowVisible(h) != 0 {
                layout();
            }
            0
        }
        MSG_LOGIN => {
            login_done();
            0
        }
        MSG_REBUILD => {
            for (_, c) in CONTROLS.with(|c| c.take()) {
                DestroyWindow(c);
            }
            NODES.with(|n| n.borrow_mut().clear());
            hotkeys();
            evaluate();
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
                if WindowFromPoint(pt) != action(HOT.with(|h| h.get()).wrapping_add(FIRST_ID)).map_or(null_mut(), ctl) {
                    set_hot(usize::MAX);
                }
            } else if wp == TIMER_APPLY {
                apply();
            } else {
                st(|s| s.sample_cpu());
                InvalidateRect(ctl(A::Timer), null(), 0);
                if st(|s| s.rotating()).unwrap_or(false) {
                    redraw_list();
                }
                if st(|s| live::is_live(&s.draft)).unwrap_or(false) {
                    sync_texts();
                    InvalidateRect(ctl(A::Verb), null(), 0);
                }
            }
            0
        }
        MSG_RPC => {
            let fresh = st(|s| s.connection_changed()).unwrap_or(false);
            let _ = fresh;
            evaluate();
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
            if wp != 0 {
                SetTimer(h, TIMER_PREVIEW, 1000, None);
                img::retry();
                PostMessageW(h, MSG_PICTURE, 0, 0);
            } else {
                KillTimer(h, TIMER_PREVIEW);
            }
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
            let id = GetDlgCtrlID(wp as HWND) as usize;
            let button = action(id).map_or(false, |a| !matches!(a, A::List | A::Every | A::Line(_) | A::Text(_) | A::BannerLink | A::Date(_)));
            set_hot(if button && wp as HWND != h { id - FIRST_ID } else { usize::MAX });
            DefWindowProcW(h, msg, wp, lp)
        }
        WM_CLOSE => {
            open_bubble(Bub::No);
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

        lang::set_system(&sys::language());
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
                message(&format!("{}\n\n{}\n{e}", t("Couldn't read your settings, so PresenceLoop stopped to keep them safe."), path.display()), MB_ICONERROR);
                return;
            }
        };
        lang::choose(cfg.s[S::Lang as usize]);
        let mut s = St::new(path, instance, cfg);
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
        let dates = INITCOMMONCONTROLSEX { dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_DATE_CLASSES };
        InitCommonControlsEx(&dates);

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
        let h = CreateWindowExW(0, class.as_ptr(), w!("PresenceLoop - Custom Discord Rich Presence (RPC)"), WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN,
            CW_USEDEFAULT, CW_USEDEFAULT, 1003, 649, null_mut(), null_mut(), inst, null());
        if h.is_null() {
            message(t("Windows couldn't create the window."), MB_ICONERROR);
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
        let target = h as usize;
        img::start(move || {
            PostMessageW(target as HWND, MSG_PICTURE, 0, 0);
        });
        apply_look(h);
        tray(NIM_ADD);
        hotkeys();
        let target = h as usize;
        rpc::start(move || {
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
            if let (Some(g), true) = (ui().rec, matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN)) {
                record(g, m.wParam as u16);
                continue;
            }
            if m.message == WM_KEYDOWN {
                let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                if ctrl && m.wParam == b'D' as usize {
                    duplicate();
                    continue;
                }
                if m.wParam == VK_F2 as usize {
                    rename();
                    continue;
                }
                if m.wParam == VK_DELETE as usize {
                    if let Some(a @ A::Pic(_)) = action(GetDlgCtrlID(m.hwnd) as usize) {
                        forget_picture(a);
                        continue;
                    }
                }
                if m.wParam == VK_ESCAPE as usize && asking().is_some() {
                    clicked(A::Later);
                    continue;
                }
                if m.wParam == VK_ESCAPE as usize {
                    if ui().page { clicked(A::Settings) } else { open_bubble(Bub::No) }
                    SetFocus(ctl(A::List));
                    continue;
                }
                if m.wParam == VK_RETURN as usize {
                    match action(GetDlgCtrlID(m.hwnd) as usize) {
                        Some(A::List) => flip_row(selected()),
                        Some(A::Line(_)) => {
                            open_bubble(Bub::No);
                            SetFocus(h);
                        }
                        Some(A::Text(_) | A::BannerLink) => apply(),
                        Some(A::Every | A::Date(_)) => { SetFocus(h); }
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
        rpc::join(); // lets the goodbyes to Discord finish
    }
}
