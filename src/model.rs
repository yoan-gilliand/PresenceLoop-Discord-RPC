//! Profiles and settings, plus reading and writing them. No Windows calls in here.

/// Text fields of a profile. The discriminant is the index into `Profile::f`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(usize)]
pub enum F {
    Title, AppId, Name, Details, DetailsUrl, State, StateUrl, PartySize, PartyMax,
    LargeKey, LargeText, LargeUrl, SmallKey, SmallText, SmallUrl,
    B1Text, B1Url, B2Text, B2Url, Start, End, Minutes, Programs, Hours, Days,
}
pub const F_KEYS: [&str; 25] = [
    "title", "app_id", "name", "details", "details_url", "state", "state_url", "party_size", "party_max",
    "large_image", "large_text", "large_url", "small_image", "small_text", "small_url",
    "button1_text", "button1_url", "button2_text", "button2_url", "start", "end", "minutes",
    "programs", "hours", "days",
];

/// Drop-down choices of a profile.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(usize)]
pub enum C { Type, Display, Time }
pub const C_KEYS: [&str; 3] = ["type", "display", "time"];

pub const TYPES: [&str; 4] = ["Playing", "Listening to", "Watching", "Competing in"];
pub const TYPE_CODES: [u8; 4] = [0, 2, 3, 5];
pub const DISPLAYS: [&str; 3] = ["Activity name", "Details", "State"];
pub const DISPLAY_CODES: [u8; 3] = [0, 2, 1];
pub const TIMES: [&str; 8] = [
    "No timer", "Since connected to Discord", "Since PresenceLoop started", "Since this status was shown",
    "My local time", "Custom start / end", "Countdown", "Looping progress bar",
];

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Profile {
    pub uid: u32,
    pub f: [String; 25],
    pub c: [usize; 3],
    pub rotate: bool,
}
impl Profile {
    pub fn t(&self, f: F) -> &str {
        self.f[f as usize].trim()
    }
    pub fn set(&mut self, f: F, v: &str) {
        self.f[f as usize] = v.to_string();
    }
    pub fn title(&self) -> &str {
        if self.t(F::Title).is_empty() { "Untitled" } else { self.t(F::Title) }
    }
    pub fn has_rules(&self) -> bool {
        [F::Programs, F::Hours, F::Days].iter().any(|&f| !self.t(f).is_empty())
    }
}

/// Text settings.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(usize)]
pub enum G { RotateSecs, IdleMinutes, RefreshSecs, HotkeyToggle, HotkeyNext }
pub const G_KEYS: [&str; 5] = ["rotate_seconds", "idle_minutes", "refresh_seconds", "hotkey_toggle", "hotkey_next"];

/// How long each profile stays up in the rotation.
pub const EVERY: [(u64, &str); 9] = [
    (15, "Every 15 s"), (30, "Every 30 s"), (60, "Every minute"), (120, "Every 2 min"), (300, "Every 5 min"),
    (600, "Every 10 min"), (900, "Every 15 min"), (1800, "Every 30 min"), (3600, "Every hour"),
];

/// Drop-down settings.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(usize)]
pub enum S { Theme, Accent, Scale, Pipe }
pub const S_KEYS: [&str; 4] = ["theme", "accent", "scale", "discord_client"];
pub const THEMES: [&str; 3] = ["Same as Windows", "Dark", "Light"];
pub const ACCENTS: [(&str, u32); 8] = [
    ("Blue", 0x3B6FE0), ("Teal", 0x0C7C7E), ("Green", 0x27784B), ("Orange", 0xB04E14),
    ("Red", 0xC93C4A), ("Pink", 0xC2428A), ("Purple", 0x7C54D0), ("Grey", 0x687080),
];
pub const SCALES: [(&str, i32); 5] = [("90%", 90), ("100%", 100), ("115%", 115), ("130%", 130), ("150%", 150)];
pub const PIPES: [&str; 5] = ["Automatic", "1st running", "2nd running", "3rd running", "4th running"];

/// On/off settings.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(usize)]
pub enum T { Rotation, Shuffle, Startup, StartHidden, ShowOnLaunch, CloseToTray, TopMost, Updates }
pub const T_KEYS: [&str; 8] = [
    "rotation", "shuffle", "run_at_startup", "start_hidden", "show_on_launch", "close_to_tray", "always_on_top",
    "check_updates",
];

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    pub g: [String; 5],
    pub s: [usize; 4],
    pub t: [bool; 8],
    pub base: usize,
    pub profiles: Vec<Profile>,
}

impl Default for Config {
    fn default() -> Self {
        let mut p = Profile { uid: 1, ..Default::default() };
        p.set(F::Title, "My status");
        p.c[C::Time as usize] = 1;
        Config {
            g: ["60".into(), String::new(), "30".into(), String::new(), String::new()],
            s: [0, 0, 1, 0],
            t: [false, false, false, false, true, true, false, true],
            base: 0,
            profiles: vec![p],
        }
    }
}

impl Config {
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
    out.push_str(&format!("rotate={}\n\n", p.rotate as u8));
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
    out.push_str(&format!("active_profile={}\n\n", c.base));
    for p in &c.profiles {
        write_profile(&mut out, p);
    }
    out
}

pub const MAX_PROFILES: usize = 500;

/// Lenient: unknown keys are ignored, bad values fall back to defaults.
pub fn read_config(text: &str) -> Config {
    let mut c = Config::default();
    c.profiles.clear();
    let mut in_profile = false;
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
            } else if k == "rotate" {
                p.rotate = v == "1";
            }
        } else if let Some(i) = G_KEYS.iter().position(|x| *x == k) {
            c.g[i] = unescape(v);
        } else if let Some(i) = S_KEYS.iter().position(|x| *x == k) {
            c.s[i] = choice(v, [THEMES.len(), ACCENTS.len(), SCALES.len(), PIPES.len()][i]);
        } else if let Some(i) = T_KEYS.iter().position(|x| *x == k) {
            c.t[i] = v == "1";
        } else if k == "active_profile" {
            c.base = v.parse().unwrap_or(0);
        }
    }
    if c.profiles.is_empty() {
        c.profiles = Config::default().profiles;
    }
    c.base = c.base.min(c.profiles.len() - 1);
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
        for i in 0..25 {
            c.profiles[0].f[i] = format!("v{i} = \\n back\\slash é🎮 [profile]");
        }
        c.profiles.push(Profile { uid: 2, rotate: true, c: [3, 2, 7], ..Default::default() });
        c.base = 1;
        assert_eq!(read_config(&write_config(&c)), c);
    }
    #[test]
    fn config_garbage() {
        for s in ["", "junk", "[profile]\ntype=99\ntime=-1\nrotate", "=\n[settings]\nactive_profile=99999\ntheme=zzz"] {
            let c = read_config(s);
            assert!(!c.profiles.is_empty() && c.base < c.profiles.len());
        }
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
