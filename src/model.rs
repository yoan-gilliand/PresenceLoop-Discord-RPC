//! Profiles and settings, plus reading and writing them. No Windows calls in here.
use crate::lang::tr;

/// Text fields of a profile. The discriminant is the index into `Profile::f`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(usize)]
pub enum F {
    Title, AppId, Name, Details, DetailsUrl, State, StateUrl, PartySize, PartyMax,
    LargeKey, LargeText, LargeUrl, SmallKey, SmallText, SmallUrl,
    B1Text, B1Url, B2Text, B2Url, Start, End, Minutes, Programs, Hours, Days, Elapsed,
}
pub const F_KEYS: [&str; 26] = [
    "title", "app_id", "name", "details", "details_url", "state", "state_url", "party_size", "party_max",
    "large_image", "large_text", "large_url", "small_image", "small_text", "small_url",
    "button1_text", "button1_url", "button2_text", "button2_url", "start", "end", "minutes",
    "programs", "hours", "days", "elapsed",
];

/// Drop-down choices of a profile.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(usize)]
pub enum C { Type, Display, Time }
pub const C_KEYS: [&str; 3] = ["type", "display", "time"];

pub const TYPES: [&str; 4] = ["Playing", "Listening to", "Watching", "Competing in"];
pub const TYPE_CODES: [u8; 4] = [0, 2, 3, 5];
pub const DISPLAYS: [&str; 3] = ["Activity name", "First line", "Second line"];
pub const DISPLAY_CODES: [u8; 3] = [0, 2, 1];
pub const TIMES: [&str; 9] = [
    "Stuck at 0:00", "Since Discord opened", "Since PresenceLoop opened", "Since now", "My local time", "Since a date", "Countdown",
    "Progress bar", "Any number I want",
];
/// The order in which the timers are offered.
pub const TIME_ORDER: [usize; 9] = [3, 5, 8, 6, 7, 4, 1, 2, 0];

/// When a status shows. "Turn" is for the ones that take turns, one after the other, on a single card.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Mode { #[default] Off, On, Turn }
pub const MODES: [Mode; 3] = [Mode::On, Mode::Turn, Mode::Off];
const MODE_NAMES: [&str; 3] = ["on", "turn", "off"];

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Profile {
    pub uid: u32,
    pub f: [String; 26],
    pub c: [usize; 3],
    pub mode: Mode,
}
impl Profile {
    pub fn t(&self, f: F) -> &str {
        self.f[f as usize].trim()
    }
    pub fn set(&mut self, f: F, v: &str) {
        self.f[f as usize] = v.to_string();
    }
    /// What the list calls it: the name the user gave it, otherwise its own first words.
    pub fn title(&self) -> &str {
        let order = if self.c[0] == 0 { [F::Title, F::Name, F::Details, F::State] } else { [F::Title, F::Details, F::Name, F::State] };
        order.iter().map(|&f| self.t(f)).find(|t| !t.is_empty()).unwrap_or(tr("Empty status"))
    }
    /// The three lines people see on the card. Discord lays "Playing" out differently from the rest.
    /// "Listening" and "Competing" show the picture's text as a line, even without a picture; elsewhere it
    /// appears when pointing at the picture. Seen in the real client in December 2026, like all rules here.
    pub fn lines(&self) -> &'static [F] {
        match self.c[0] { 0 => &[F::Name, F::Details, F::State], 2 => &[F::Details, F::State], _ => &[F::Details, F::State, F::LargeText] }
    }
    /// What the user would call the line that holds `f`.
    pub fn line_name(&self, f: F) -> &'static str {
        ["First line", "Second line", "Third line"].get(self.lines().iter().position(|l| *l == f).unwrap_or(9)).copied().unwrap_or("Activity name")
    }
    /// What can appear under the user's name, in the order of `DISPLAYS`.
    pub fn display_names(&self) -> [&'static str; 3] {
        [if self.c[0] == 0 { "First line" } else { DISPLAYS[0] }, self.line_name(F::Details), self.line_name(F::State)]
    }
    /// Does Discord draw a bar when it gets both a start and an end?
    pub fn has_bar(&self) -> bool {
        matches!(self.c[0], 1 | 2)
    }
    /// Timers to offer. Counting up works everywhere. "Listening" ignores an end without a start, so it has no
    /// countdown. Without a bar, start and end together are just a countdown. A choice made earlier stays listed.
    pub fn timers(&self) -> Vec<usize> {
        let fits = |t: usize| match t { 6 => self.c[0] != 1, 7 => self.has_bar(), _ => true };
        TIME_ORDER.iter().copied().filter(|t| fits(*t) || self.c[2] == *t).collect()
    }
    pub fn has_rules(&self) -> bool {
        let days = crate::live::day_set(self.t(F::Days));
        !self.t(F::Programs).is_empty() || !self.t(F::Hours).is_empty() || !self.t(F::Days).is_empty() && days != [true; 7]
    }
}

/// Text settings.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(usize)]
pub enum G { RotateSecs, IdleMinutes, RefreshSecs, HotkeyToggle, HotkeyNext, Banner }
pub const G_KEYS: [&str; 6] = ["rotate_seconds", "idle_minutes", "refresh_seconds", "hotkey_toggle", "hotkey_next", "banner"];

/// Steps of the - and + buttons for how long each status stays up; anything in between can be typed.
pub const EVERY: [u64; 14] = [5, 10, 15, 30, 45, 60, 120, 300, 600, 900, 1800, 3600, 7200, 14_400];
pub const MIN_EVERY: u64 = 5;
pub fn step_every(now: u64, up: bool) -> u64 {
    if up { EVERY.iter().copied().find(|e| *e > now).unwrap_or(now) } else { EVERY.iter().rev().copied().find(|e| *e < now).unwrap_or(now) }
}
/// "45" (seconds), "90 s", "1m30", "5 min", "2h", "1:30" (minutes and seconds) or "627:17:36" to seconds.
pub fn parse_span(s: &str) -> Option<u64> {
    let s = s.trim().to_lowercase();
    if s.contains(':') {
        let v: Vec<u64> = s.split(':').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
        return match v[..] {
            [m, s] if s < 60 && m < 1_000_000 => Some(m * 60 + s),
            [h, m, s] if m < 60 && s < 60 && h < 1_000_000 => Some(h * 3600 + m * 60 + s),
            _ => None,
        };
    }
    let (mut total, mut last, mut n, mut unit, mut any) = (0u64, 1u64, String::new(), String::new(), false);
    // A number without a unit counts in the next smaller unit: "1m30" is a minute and 30 seconds.
    let mut flush = |n: &mut String, unit: &mut String| -> Option<()> {
        if n.is_empty() {
            return unit.trim().is_empty().then_some(());
        }
        let k = match unit.trim().chars().next() { Some('h') => 3600, Some('m') => 60, Some('s') => 1, None => if last == 3600 { 60 } else { 1 }, _ => return None };
        total = total.checked_add(n.parse::<u64>().ok()?.checked_mul(k)?)?;
        last = k;
        any = true;
        n.clear();
        unit.clear();
        Some(())
    };
    for c in s.chars() {
        if c.is_ascii_digit() {
            if !unit.trim().is_empty() {
                flush(&mut n, &mut unit)?;
            }
            n.push(c);
        } else {
            unit.push(c);
        }
    }
    flush(&mut n, &mut unit)?;
    (any && total < 4_000_000_000).then_some(total)
}
/// Seconds as "45 s", "1 min", "1 min 30" or "2 h".
pub fn show_span(s: u64) -> String {
    match (s / 3600, s / 60 % 60, s % 60) {
        (0, 0, s) => format!("{s} s"),
        (0, m, 0) => format!("{m} min"),
        (0, m, s) => format!("{m} min {s:02}"),
        (h, 0, 0) => format!("{h} h"),
        (h, m, _) => format!("{h} h {m:02}"),
    }
}

/// Drop-down settings.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(usize)]
pub enum S { Theme, Accent, Scale, Pipe, Lang }
pub const S_KEYS: [&str; 5] = ["theme", "accent", "scale", "discord_client", "language"];
pub const THEMES: [&str; 3] = ["Same as the computer", "Dark", "Light"];
pub const S_MAX: [usize; 5] = [THEMES.len(), ACCENTS.len(), SCALES.len(), PIPES.len(), crate::lang::NAMES.len() + 1];
pub const ACCENTS: [(&str, u32); 9] = [
    ("Blue", 0x3B6FE0), ("Teal", 0x0C7C7E), ("Green", 0x27784B), ("Orange", 0xB04E14),
    ("Red", 0xC93C4A), ("Pink", 0xC2428A), ("Purple", 0x7C54D0), ("Grey", 0x687080), ("Mint", 0x6FC795),
];
pub const SCALES: [(&str, i32); 5] = [("90%", 90), ("100%", 100), ("115%", 115), ("130%", 130), ("150%", 150)];
pub const PIPES: [&str; 5] = ["Automatic", "1st running", "2nd running", "3rd running", "4th running"];

/// On/off settings.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(usize)]
pub enum T { Shuffle, Startup, StartHidden, ShowOnLaunch, CloseToTray, TopMost, Updates, Pictures }
pub const T_KEYS: [&str; 8] = [
    "shuffle", "run_at_startup", "start_hidden", "show_on_launch", "close_to_tray", "always_on_top",
    "check_updates", "load_pictures",
];

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    pub g: [String; 6],
    pub s: [usize; 5],
    pub t: [bool; 8],
    /// Pictures used before, newest first, offered again in the picture picker.
    pub images: Vec<String>,
    pub profiles: Vec<Profile>,
}

impl Default for Config {
    fn default() -> Self {
        let mut p = Profile { uid: 1, ..Default::default() };
        p.c = [1, 1, 3];
        p.mode = Mode::On;
        Config {
            g: ["60".into(), String::new(), "30".into(), String::new(), String::new(), String::new()],
            s: [0, 8, 1, 0, 0],
            t: [false, false, false, true, true, false, true, true],
            images: vec![],
            profiles: vec![p],
        }
    }
}

impl Config {
    /// Remembers a picture for the picker.
    pub fn keep_image(&mut self, k: &str) {
        let k = k.trim();
        if k.is_empty() || k.contains('{') || k.chars().count() > 256 || self.images.iter().any(|i| i == k) {
            return;
        }
        self.images.insert(0, k.to_string());
        self.images.truncate(MAX_IMAGES);
    }
    pub fn forget_image(&mut self, k: &str) {
        self.images.retain(|i| i != k);
    }
    pub fn on(&self, t: T) -> bool {
        self.t[t as usize]
    }
    /// A numeric setting, clamped; `def` when blank or invalid.
    pub fn number(&self, g: G, def: u64, min: u64, max: u64) -> u64 {
        self.g[g as usize].trim().parse::<u64>().map_or(def, |n| n.clamp(min, max))
    }
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\r', "").replace('\n', "\\n")
}
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some(c) => out.push(c),
            None => out.push('\\'),
        }
    }
    out
}

fn choice(v: &str, max: usize) -> usize {
    v.parse::<usize>().ok().filter(|&n| n < max).unwrap_or(0)
}

pub fn write_profile(out: &mut String, p: &Profile) {
    out.push_str("[profile]\n");
    for (k, v) in F_KEYS.iter().zip(&p.f) {
        if !v.is_empty() {
            out.push_str(&format!("{k}={}\n", escape(v)));
        }
    }
    for (k, v) in C_KEYS.iter().zip(&p.c) {
        out.push_str(&format!("{k}={v}\n"));
    }
    let mode = MODES.iter().position(|m| *m == p.mode).unwrap_or(2);
    out.push_str(&format!("show={}\n\n", MODE_NAMES[mode]));
}

pub fn write_config(c: &Config) -> String {
    let mut out = String::from("[settings]\n");
    for (k, v) in G_KEYS.iter().zip(&c.g) {
        out.push_str(&format!("{k}={}\n", escape(v)));
    }
    for (k, v) in S_KEYS.iter().zip(&c.s) {
        out.push_str(&format!("{k}={v}\n"));
    }
    for (k, v) in T_KEYS.iter().zip(&c.t) {
        out.push_str(&format!("{k}={}\n", *v as u8));
    }
    for i in &c.images {
        out.push_str(&format!("picture={}\n", escape(i)));
    }
    out.push('\n');
    for p in &c.profiles {
        write_profile(&mut out, p);
    }
    out
}

pub const MAX_PROFILES: usize = 500;
pub const MAX_IMAGES: usize = 45;

/// Lenient: unknown keys are ignored, bad values fall back to defaults.
pub fn read_config(text: &str) -> Config {
    let mut c = Config::default();
    c.profiles.clear();
    let mut in_profile = false;
    let mut old = true; // from version 1.0, which had no languages
    // Before version 1.2 one status was chosen, or the marked ones took turns if the rotation was on.
    let (mut before, mut chosen, mut rotation, mut marked) = (true, 0usize, false, Vec::new());
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim_end_matches('\r');
        if line.trim() == "[profile]" {
            if c.profiles.len() >= MAX_PROFILES {
                break;
            }
            in_profile = true;
            c.profiles.push(Profile { uid: c.profiles.len() as u32 + 1, ..Default::default() });
            continue;
        }
        if line.trim() == "[settings]" {
            in_profile = false;
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let k = k.trim();
        if in_profile {
            let Some(p) = c.profiles.last_mut() else { continue };
            if let Some(i) = F_KEYS.iter().position(|x| *x == k) {
                p.f[i] = unescape(v);
            } else if let Some(i) = C_KEYS.iter().position(|x| *x == k) {
                p.c[i] = choice(v, [TYPES.len(), DISPLAYS.len(), TIMES.len()][i]);
            } else if k == "show" {
                before = false;
                p.mode = MODE_NAMES.iter().position(|m| *m == v.trim()).map_or(Mode::Off, |i| MODES[i]);
            } else if k == "rotate" && v == "1" {
                marked.push(p.uid);
            }
        } else if let Some(i) = G_KEYS.iter().position(|x| *x == k) {
            c.g[i] = unescape(v);
        } else if let Some(i) = S_KEYS.iter().position(|x| *x == k) {
            c.s[i] = choice(v, S_MAX[i]);
            old &= i != S::Lang as usize;
        } else if let Some(i) = T_KEYS.iter().position(|x| *x == k) {
            c.t[i] = v == "1";
        } else if k == "picture" {
            if c.images.len() < MAX_IMAGES {
                c.images.push(unescape(v));
            }
        } else if k == "active_profile" {
            chosen = v.parse().unwrap_or(0);
        } else if k == "rotation" {
            rotation = v == "1";
        }
    }
    if c.profiles.is_empty() {
        c.profiles = Config::default().profiles;
        before = false;
    }
    if before {
        let turns = rotation && !marked.is_empty();
        for (i, p) in c.profiles.iter_mut().enumerate() {
            p.mode = if turns && marked.contains(&p.uid) { Mode::Turn } else if p.has_rules() || !turns && i == chosen { Mode::On } else { Mode::Off };
        }
    }
    if old {
        // The old default colour gives way to the new one; a colour the user picked stays.
        if c.s[S::Accent as usize] == 0 {
            c.s[S::Accent as usize] = 8;
        }
        for i in 0..c.profiles.len() {
            for f in [F::LargeKey, F::SmallKey] {
                let k = c.profiles[i].t(f).to_string();
                c.keep_image(&k);
            }
        }
    }
    c
}

fn unxml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(a) = rest.find('&') {
        out.push_str(&rest[..a]);
        rest = &rest[a..];
        let Some(b) = rest.find(';').filter(|b| *b < 12) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let e = &rest[1..b];
        let ch = match e {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => e
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| e.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => out.push(c),
            None => out.push_str(&rest[..=b]),
        }
        rest = &rest[b + 1..];
    }
    out.push_str(rest);
    out
}

/// Reads a CustomRP `.crp` preset (flat XML).
pub fn read_crp(xml: &str) -> Option<Profile> {
    let get = |tag: &str| -> Option<String> {
        let open = format!("<{tag}>");
        let a = xml.find(&open)? + open.len();
        let b = xml[a..].find(&format!("</{tag}>"))?;
        Some(unxml(&xml[a..a + b]))
    };
    if !xml.contains("<Preset") {
        return None;
    }
    let mut p = Profile::default();
    for (tag, f) in [
        ("ID", F::AppId), ("Name", F::Name), ("Details", F::Details), ("DetailsURL", F::DetailsUrl),
        ("State", F::State), ("StateURL", F::StateUrl), ("LargeKey", F::LargeKey), ("LargeText", F::LargeText),
        ("LargeURL", F::LargeUrl), ("SmallKey", F::SmallKey), ("SmallText", F::SmallText), ("SmallURL", F::SmallUrl),
        ("Button1Text", F::B1Text), ("Button1URL", F::B1Url), ("Button2Text", F::B2Text), ("Button2URL", F::B2Url),
    ] {
        p.set(f, &get(tag).unwrap_or_default());
    }
    for (tag, f) in [("PartySize", F::PartySize), ("PartyMax", F::PartyMax)] {
        p.set(f, &get(tag).filter(|v| v != "0").unwrap_or_default());
    }
    let num = |tag: &str| get(tag).and_then(|v| v.trim().parse::<u8>().ok()).unwrap_or(0);
    p.c[0] = TYPE_CODES.iter().position(|t| *t == num("Type")).unwrap_or(0);
    p.c[1] = DISPLAY_CODES.iter().position(|t| *t == num("Display")).unwrap_or(0);
    p.c[2] = match num("Timestamps") { 0 => 1, 1 => 2, 2 => 4, 3 => 5, 4 => 3, _ => 0 };
    let date = |tag: &str| get(tag).map(|d| d.chars().take(16).collect::<String>().replace('T', " ")).unwrap_or_default();
    if p.c[2] == 5 {
        p.set(F::Start, &date("CustomTimestamp"));
        if get("CustomTimestampEndEnabled").as_deref() == Some("true") {
            p.set(F::End, &date("CustomTimestampEnd"));
        }
    }
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn config_roundtrip() {
        let mut c = Config::default();
        c.t[T::Shuffle as usize] = true;
        c.s[S::Accent as usize] = 6;
        for i in 0..26 {
            c.profiles[0].f[i] = format!("v{i} = \\n back\\slash é🎮 [profile]");
        }
        c.profiles.push(Profile { uid: 2, mode: Mode::Turn, c: [3, 2, 7], ..Default::default() });
        c.profiles.push(Profile { uid: 3, ..Default::default() });
        c.images = vec!["https://a.b/c.png".into(), "x = y".into()];
        assert_eq!(read_config(&write_config(&c)), c);
    }
    #[test]
    fn lines_follow_the_type() {
        let mut p = Profile::default();
        assert_eq!((p.lines().len(), p.line_name(F::Details), p.display_names()), (3, "Second line", ["First line", "Second line", "Third line"]));
        assert_eq!(p.timers(), [3, 5, 8, 6, 4, 1, 2, 0]);
        p.c[0] = 1;
        assert_eq!((p.lines()[2], p.line_name(F::State), p.timers()), (F::LargeText, "Second line", vec![3, 5, 8, 7, 4, 1, 2, 0]));
        p.c[0] = 2;
        assert_eq!((p.lines(), p.display_names()[0]), (&[F::Details, F::State][..], "Activity name"));
        assert_eq!(p.timers(), [3, 5, 8, 6, 7, 4, 1, 2, 0]);
        p.c[0] = 3;
        assert_eq!((p.lines()[2], p.has_bar()), (F::LargeText, false));
    }
    #[test]
    fn pictures_can_be_forgotten() {
        let mut c = Config::default();
        for k in ["https://a.b/1", "https://a.b/2"] {
            c.keep_image(k);
        }
        c.forget_image("https://a.b/2");
        assert_eq!(c.images, ["https://a.b/1"]);
    }
    #[test]
    fn spans() {
        for (t, n) in [("45", 45), ("90 s", 90), ("1m30", 90), ("5 min", 300), ("2h", 7200), ("1h30", 5400), ("1:30", 90), ("627:17:36", 2_258_256), ("1 min 30", 90), ("1 h 05", 3900)] {
            assert_eq!(parse_span(t), Some(n), "{t}");
        }
        for t in ["", "x", "5 x", "min", "1:99", "1:2:3:4", "-5", "99999999999999999999h"] {
            assert_eq!(parse_span(t), None, "{t}");
        }
        for n in [5, 60, 90, 3600, 5400, 86_400] {
            assert_eq!(parse_span(&show_span(n)), Some(n));
        }
        assert_eq!((step_every(60, true), step_every(5, false), step_every(61, false), step_every(99_999, true)), (120, 5, 60, 99_999));
    }
    #[test]
    fn config_garbage() {
        for s in ["", "junk", "[profile]\ntype=99\ntime=-1\nrotate", "=\n[settings]\nactive_profile=99999\ntheme=zzz"] {
            let c = read_config(s);
            assert!(!c.profiles.is_empty());
        }
    }
    /// What showed before version 1.2 must still show.
    #[test]
    fn older_settings() {
        let modes = |head: &str| {
            let text = format!("[settings]\n{head}[profile]\nrotate=1\n[profile]\nrotate=0\n[profile]\nrotate=1\n[profile]\nhours=09:00-17:00\nrotate=0\n");
            read_config(&text).profiles.iter().map(|p| p.mode).collect::<Vec<_>>()
        };
        assert_eq!(modes("rotation=1\nactive_profile=1\n"), [Mode::Turn, Mode::Off, Mode::Turn, Mode::On]);
        assert_eq!(modes("rotation=0\nactive_profile=1\n"), [Mode::Off, Mode::On, Mode::Off, Mode::On]);
    }
    #[test]
    fn crp() {
        let x = "<?xml version=\"1.0\"?>\n<Preset xmlns:xsi=\"x\">\n<ID>123</ID><Type>3</Type><Display>2</Display><Details>a &amp; b &#x1F3AE;</Details><State /><PartySize>2</PartySize><PartyMax>5</PartyMax><Timestamps>3</Timestamps><CustomTimestamp>2026-12-26T10:20:30+01:00</CustomTimestamp><CustomTimestampEndEnabled>false</CustomTimestampEndEnabled><Button1Text>Hi</Button1Text><Button1URL>https://a.b/?x=1&amp;y=2</Button1URL></Preset>";
        let p = read_crp(x).unwrap();
        assert_eq!(p.t(F::Details), "a & b 🎮");
        assert_eq!(p.t(F::B1Url), "https://a.b/?x=1&y=2");
        assert_eq!(p.c, [2, 1, 5]);
        assert_eq!(p.t(F::Start), "2026-12-26 10:20");
        assert_eq!(p.t(F::PartyMax), "5");
        assert!(read_crp("<html>").is_none());
        assert_eq!(unxml("&&bogus;&#xD800;&amp"), "&&bogus;&#xD800;&amp");
    }
}
