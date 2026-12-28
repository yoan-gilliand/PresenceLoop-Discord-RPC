//! Turns a profile into what Discord should show right now, and decides which profile that is.
use crate::json::quote;
use crate::lang::{tr, trf};
use crate::model::*;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Local { pub y: i64, pub mo: u32, pub d: u32, pub h: u32, pub mi: u32, pub s: u32, pub wd: u32 }

/// Facts about "now" that the Windows side supplies.
#[derive(Clone)]
pub struct Ctx {
    pub now_ms: i64,
    pub local: Local,
    pub connected_ms: i64,
    pub started_ms: i64,
    pub shown_ms: i64,
    pub refresh_ms: i64,
    pub uptime_s: u64,
    pub cpu: u32,
    pub ram: u32,
    pub battery: Option<u32>,
    pub to_utc: fn(Local) -> Option<i64>,
}

pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((m as i64 + 9) % 12) + 2) / 5 + d as i64 - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// "2026-12-31", "2026-12-31 18:30" or "2026-12-31 18:30:15".
pub fn parse_date(s: &str) -> Option<Local> {
    let s = s.trim().replace('T', " ");
    let (d, t) = s.split_once(' ').unwrap_or((&s, "0:0"));
    let mut d = d.split('-');
    let (y, mo, da): (i64, u32, u32) = (d.next()?.parse().ok()?, d.next()?.parse().ok()?, d.next()?.parse().ok()?);
    let mut t = t.trim().split(':');
    let (h, mi): (u32, u32) = (t.next()?.parse().ok()?, t.next()?.parse().ok()?);
    let sec: u32 = match t.next() { Some(x) => x.parse().ok()?, None => 0 };
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let max = match mo { 2 => 28 + leap as u32, 4 | 6 | 9 | 11 => 30, 1..=12 => 31, _ => return None };
    let ok = (1971..=5000).contains(&y) && (1..=max).contains(&da) && h < 24 && mi < 60 && sec < 60
        && d.next().is_none() && t.next().is_none();
    ok.then_some(Local { y, mo, d: da, h, mi, s: sec, wd: 0 })
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

fn span(secs: i64) -> String {
    let s = secs.max(0);
    let (d, h, m) = (s / 86400, s / 3600 % 24, s / 60 % 60);
    if d > 0 { format!("{d}d {h}h") } else if h > 0 { format!("{h}h {m}m") } else { format!("{m}m") }
}

/// Name and explanation of every live value, for the Insert menu.
pub const TOKENS: [(&str, &str); 17] = [
    ("{time}", "Time, 24-hour"), ("{time12}", "Time, 12-hour"), ("{date}", "Date"), ("{weekday}", "Day of the week"),
    ("{day}", "Day of the month"), ("{month}", "Month"), ("{year}", "Year"), ("{greeting}", "Good morning / afternoon / evening"),
    ("{cpu}", "Processor use"), ("{ram}", "Memory use"), ("{battery}", "Battery level"), ("{uptime}", "How long the PC has been on"),
    ("{shown}", "How long this status has been up"), ("{countdown:2027-12-25}", "Time left until a date"),
    ("{days:2027-12-25}", "Days left until a date"), ("{since:2020-01-01}", "Days since a date"), ("{random:one|two|three}", "Random pick at each refresh"),
];

/// Replaces `{tokens}`; anything unknown is left exactly as typed.
pub fn expand(s: &str, c: &Ctx) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(a) = rest.find('{') {
        out.push_str(&rest[..a]);
        rest = &rest[a..];
        let Some(b) = rest.find('}') else { break };
        match token(&rest[1..b], c) {
            Some(v) => {
                out.push_str(&v);
                rest = &rest[b + 1..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn token(t: &str, c: &Ctx) -> Option<String> {
    let l = &c.local;
    let (name, arg) = t.split_once(':').unwrap_or((t, ""));
    let until = || Some(((c.to_utc)(parse_date(arg)?)? - c.now_ms) / 1000);
    let day_diff = || {
        let d = parse_date(arg)?;
        Some(days_from_civil(d.y, d.mo, d.d) - days_from_civil(l.y, l.mo, l.d))
    };
    Some(match name.to_ascii_lowercase().as_str() {
        "time" => format!("{:02}:{:02}", l.h, l.mi),
        "time12" => format!("{}:{:02} {}", (l.h + 11) % 12 + 1, l.mi, if l.h < 12 { "AM" } else { "PM" }),
        "date" => format!("{:04}-{:02}-{:02}", l.y, l.mo, l.d),
        "weekday" => tr(WEEKDAYS[l.wd as usize % 7]).into(),
        "day" => l.d.to_string(),
        "month" => tr(MONTHS[(l.mo as usize + 11) % 12]).into(),
        "year" => l.y.to_string(),
        "greeting" => match l.h { 5..=11 => tr("Good morning"), 12..=17 => tr("Good afternoon"), _ => tr("Good evening") }.into(),
        "cpu" => format!("{}%", c.cpu),
        "ram" => format!("{}%", c.ram),
        "battery" => c.battery.map_or("AC power".into(), |b| format!("{b}%")),
        "uptime" => span(c.uptime_s as i64),
        "shown" => span((c.now_ms - c.shown_ms) / 1000),
        "countdown" => span(until()?),
        "days" => day_diff()?.max(0).to_string(),
        "since" => (-day_diff()?).max(0).to_string(),
        "random" if !arg.is_empty() => {
            let v: Vec<&str> = arg.split('|').collect();
            // Stable within one refresh period so the preview and Discord agree.
            let mut x = (c.now_ms / c.refresh_ms.max(1000)) as u64 ^ 0x9E37_79B9_7F4A_7C15;
            x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            v[((x ^ (x >> 31)) % v.len() as u64) as usize].into()
        }
        _ => return None,
    })
}

/// Cuts to `max` UTF-16 units (how Discord's limits are counted) without splitting a character.
fn cut16(s: &str, max: usize) -> String {
    let mut n = 0;
    s.chars().take_while(|c| { n += c.len_utf16(); n <= max }).collect()
}
fn cut8(s: &str, max: usize) -> String {
    let mut n = 0;
    s.chars().take_while(|c| { n += c.len_utf8(); n <= max }).collect()
}

/// Everything that will be sent, already expanded and checked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub kind: usize,
    pub display: usize,
    pub name: String,
    pub details: String,
    pub details_url: String,
    pub state: String,
    pub state_url: String,
    pub party: Option<(u32, u32)>,
    pub large: [String; 3],
    pub small: [String; 3],
    pub buttons: Vec<(String, String)>,
    pub start: Option<i64>,
    pub end: Option<i64>,
    pub warnings: Vec<String>,
}

/// The year 2100, in milliseconds.
const NEVER: i64 = 4_102_444_800_000;
pub fn build(p: &Profile, c: &Ctx) -> View {
    let mut w: Vec<String> = Vec::new();
    let mut v = View { kind: p.c[0], display: p.c[1], ..Default::default() };
    let text = |f: F, label: &str, max: usize, w: &mut Vec<String>| {
        let s = expand(p.t(f), c);
        let s = s.trim();
        if s.encode_utf16().count() > max {
            w.push(trf("{0} is cut to {1} characters.", &[tr(label), &max.to_string()]));
        }
        let s = cut16(s, max);
        if s.encode_utf16().count() == 1 {
            w.push(trf("{0} needs at least 2 characters.", &[tr(label)]));
            return String::new();
        }
        s
    };
    v.name = text(F::Name, p.line_name(F::Name), 128, &mut w);
    v.details = text(F::Details, p.line_name(F::Details), 128, &mut w);
    v.state = text(F::State, p.line_name(F::State), 128, &mut w);
    v.large[1] = text(F::LargeText, if p.lines().contains(&F::LargeText) { "Third line" } else { "Picture text" }, 128, &mut w);
    v.small[1] = text(F::SmallText, "Small picture text", 128, &mut w);
    let url = |f: F, label: &str, max: usize, w: &mut Vec<String>| {
        let s = expand(p.t(f), c);
        if s.trim().is_empty() {
            return String::new();
        }
        check_url(&s, max).unwrap_or_else(|| {
            w.push(trf("{0} isn't a valid web link.", &[tr(label)]));
            String::new()
        })
    };
    v.details_url = url(F::DetailsUrl, if p.c[0] == 0 { "Second line link" } else { "First line link" }, 256, &mut w);
    v.state_url = url(F::StateUrl, if p.c[0] == 0 { "Third line link" } else { "Second line link" }, 256, &mut w);
    v.large[2] = url(F::LargeUrl, "Picture link", 256, &mut w);
    v.small[2] = url(F::SmallUrl, "Small picture link", 256, &mut w);
    for (f, label, slot) in [(F::LargeKey, "Picture", 0), (F::SmallKey, "Small picture", 1)] {
        let s = expand(p.t(f), c);
        let s = s.trim();
        let key = if s.contains("://") { check_url(s, 256) } else { (s.encode_utf16().count() <= 256).then(|| s.to_string()) };
        let key = key.unwrap_or_else(|| {
            w.push(trf("{0} isn't a valid web link.", &[tr(label)]));
            String::new()
        });
        let low = key.to_ascii_lowercase();
        if low.contains("discordapp.") && low.contains("/attachments/") {
            w.push(tr("Links copied from a Discord chat stop working after a day. Use a picture hosted elsewhere.").into());
        } else if !key.is_empty() && !key.contains("://") && p.t(F::AppId).is_empty() {
            w.push(trf("\"{0}\" isn't a link. Picture names only work with your own Discord app ID.", &[&key]));
        }
        if slot == 0 { v.large[0] = key } else { v.small[0] = key }
    }
    for (t, u, n) in [(F::B1Text, F::B1Url, 1), (F::B2Text, F::B2Url, 2)] {
        let label = expand(p.t(t), c);
        let label = label.trim();
        if label.is_empty() && p.t(u).is_empty() {
            continue;
        }
        let link = url(u, ["Button 1 link", "Button 2 link"][n - 1], 512, &mut w);
        if label.is_empty() || p.t(u).is_empty() {
            w.push(tr("A button needs both a text and a link.").into());
        } else if !link.is_empty() {
            if label.len() > 31 {
                w.push(tr("The button text is too long and gets cut.").into());
            }
            v.buttons.push((cut8(label, 31), link));
        }
    }
    let num = |f: F| expand(p.t(f), c).trim().trim_end_matches('%').parse::<u32>().ok().filter(|n| *n > 0 && *n <= 1_000_000);
    match (num(F::PartySize), num(F::PartyMax)) {
        // Discord shows the group for "Playing" only.
        _ if p.c[0] != 0 => {}
        (Some(a), Some(b)) => {
            v.party = Some((a, b.max(a)));
            if v.state.is_empty() {
                w.push(trf("The group size only shows next to a text: {0}", &[tr(p.line_name(F::State))]));
            }
        }
        (None, None) if p.t(F::PartySize).is_empty() && p.t(F::PartyMax).is_empty() => {}
        _ => w.push(tr("The group size needs two numbers above 0.").into()),
    }
    let minutes = num(F::Minutes).map(|m| m.min(60 * 24 * 365) as i64 * 60_000);
    match p.c[2] {
        1 => v.start = Some(c.connected_ms),
        2 => v.start = Some(c.started_ms),
        3 => v.start = Some(c.shown_ms),
        4 => v.start = Some(c.now_ms - ((c.local.h * 3600 + c.local.mi * 60 + c.local.s) as i64) * 1000 - c.now_ms.rem_euclid(1000)),
        5 => {
            for (f, label, slot) in [(F::Start, "Start", 0), (F::End, "End", 1)] {
                if p.t(f).is_empty() {
                    continue;
                }
                match parse_date(p.t(f)).and_then(c.to_utc) {
                    Some(ms) if slot == 0 => v.start = Some(ms),
                    Some(ms) => v.end = Some(ms),
                    None => w.push(trf("{0} should look like 2027-12-31 18:30.", &[tr(label)])),
                }
            }
            // "Listening" ignores an end that comes alone.
            if p.c[0] == 1 && v.start.is_none() && v.end.map_or(false, |e| e > c.shown_ms) {
                v.start = Some(c.shown_ms);
            }
            if let (Some(a), Some(b)) = (v.start, v.end) {
                if b <= a {
                    w.push(tr("The end must be after the start.").into());
                    v.end = None;
                }
            }
        }
        6 => match minutes {
            Some(m) => {
                v.end = Some(c.shown_ms + m);
                v.start = (p.c[0] == 1).then_some(c.shown_ms);
            }
            None => w.push(tr("Set how many minutes it lasts.").into()),
        },
        7 => match minutes {
            Some(m) => {
                let s = c.shown_ms + (c.now_ms - c.shown_ms).max(0) / m * m;
                v.start = Some(s);
                v.end = Some(s + m);
            }
            None => w.push(tr("Set how many minutes it lasts.").into()),
        },
        8 => match parse_span(p.t(F::Elapsed)) {
            Some(s) => v.start = Some((c.shown_ms - s as i64 * 1000).max(1000)),
            None => w.push(tr("Type a time such as 627:17:36.").into()),
        },
        _ => {}
    }
    // Discord always shows a timer: without one it counts from the latest change. A start that is still far
    // away stays at 0:00, which is also where a countdown ends.
    if v.end.map_or(v.start.is_none(), |e| e <= c.now_ms) {
        v.start = Some(NEVER);
        v.end = None;
    }
    v.warnings = w;
    v
}

/// Only plain http(s) links; adds https:// when the scheme is missing.
pub fn check_url(s: &str, max: usize) -> Option<String> {
    let s = s.trim();
    let s = if s.contains("://") { s.to_string() } else { format!("https://{s}") };
    let low = s.to_ascii_lowercase();
    let host = low.strip_prefix("https://").or_else(|| low.strip_prefix("http://"))?;
    let host = host.split(['/', '?', '#']).next()?;
    let ok = !host.is_empty() && !host.starts_with('.') && host.contains('.')
        && !s.chars().any(|c| c.is_whitespace() || c.is_control()) && s.encode_utf16().count() <= max;
    ok.then_some(s)
}

impl View {
    /// Nothing worth showing to anyone yet.
    pub fn blank(&self) -> bool {
        self.name.is_empty() && self.details.is_empty() && self.state.is_empty() && self.large[0].is_empty()
    }
    /// Discord shows only one of several statuses that have the same name, even from different
    /// applications. Invisible characters make them different; a missing name becomes the application's.
    pub fn name_apart(&mut self, app_name: &str, n: usize) {
        if self.name.is_empty() {
            self.name = app_name.into();
        }
        if !self.name.is_empty() && self.name.encode_utf16().count() + n <= 128 {
            self.name.push_str(&"\u{2060}".repeat(n));
        }
    }
    /// The `activity` object Discord expects.
    pub fn json(&self) -> String {
        let mut o = format!("{{\"type\":{},\"status_display_type\":{}", TYPE_CODES[self.kind.min(3)], DISPLAY_CODES[self.display.min(2)]);
        let put = |o: &mut String, k: &str, v: &str| {
            if !v.is_empty() {
                if !o.ends_with('{') {
                    o.push(',');
                }
                quote(o, k);
                o.push(':');
                quote(o, v);
            }
        };
        put(&mut o, "name", &self.name);
        put(&mut o, "details", &self.details);
        put(&mut o, "state", &self.state);
        if !self.details.is_empty() { put(&mut o, "details_url", &self.details_url); }
        if !self.state.is_empty() { put(&mut o, "state_url", &self.state_url); }
        let mut a = String::from("{");
        for (img, n) in [(&self.large, "large"), (&self.small, "small")] {
            // The big picture's text can be a line of its own, with or without the picture.
            if !img[0].is_empty() || n == "large" {
                put(&mut a, &format!("{n}_image"), &img[0]);
                put(&mut a, &format!("{n}_text"), &img[1]);
            }
            if !img[0].is_empty() {
                put(&mut a, &format!("{n}_url"), &img[2]);
            }
        }
        if a.len() > 1 {
            o.push_str(&format!(",\"assets\":{a}}}"));
        }
        if let Some((n, m)) = self.party {
            o.push_str(&format!(",\"party\":{{\"id\":\"presenceloop\",\"size\":[{n},{m}]}}"));
        }
        let t: Vec<String> = [("start", self.start), ("end", self.end)].iter()
            .filter_map(|(k, v)| v.filter(|v| *v > 0).map(|v| format!("\"{k}\":{v}"))).collect();
        if !t.is_empty() {
            o.push_str(&format!(",\"timestamps\":{{{}}}", t.join(",")));
        }
        if !self.buttons.is_empty() {
            let b: Vec<String> = self.buttons.iter().map(|(l, u)| {
                let mut s = String::from("{");
                put(&mut s, "label", l);
                put(&mut s, "url", u);
                s + "}"
            }).collect();
            o.push_str(&format!(",\"buttons\":[{}]", b.join(",")));
        }
        o + "}"
    }
}

/// Does the text change by itself?
pub fn is_live(p: &Profile) -> bool {
    p.f[F::Name as usize..=F::B2Url as usize].iter().any(|s| s.contains('{') && s.contains('}'))
}

fn hm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':').unwrap_or((s.trim(), "0"));
    let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
    (h <= 24 && m < 60 && h * 60 + m <= 1440).then_some(h * 60 + m)
}
/// Hours such as "09:00-17:00, 20:00-02:00" on days such as "Mon-Fri" or "Sat, Sun"; blank means any.
/// The part of a night after midnight belongs to the day on which it began. Equal ends mean the whole day.
pub fn moment_match(hours: &str, days: &str, l: &Local) -> bool {
    let set = if days.trim().is_empty() { [true; 7] } else { day_set(days) };
    let today = (l.wd as usize + 6) % 7;
    let (today, yesterday) = (set[today], set[(today + 6) % 7]);
    if hours.trim().is_empty() {
        return today;
    }
    let now = l.h * 60 + l.mi;
    hours.split(',').any(|r| {
        let Some((a, b)) = r.split_once('-') else { return false };
        match (hm(a), hm(b)) {
            (Some(a), Some(b)) if a < b => today && a <= now && now < b,
            (Some(a), Some(b)) => today && now >= a || yesterday && now < b,
            _ => false,
        }
    })
}
fn wd(s: &str) -> Option<u32> {
    let s: String = s.trim().to_lowercase().chars().take(3).collect();
    (s.len() == 3).then(|| WEEKDAYS.iter().position(|w| w.to_lowercase().starts_with(&s)).map(|n| n as u32)).flatten()
}
/// The days named in "Mon-Fri" or "Sat, Sun", from Monday to Sunday.
pub fn day_set(s: &str) -> [bool; 7] {
    std::array::from_fn(|i| {
        let d = (i as u32 + 1) % 7;
        s.split(',').any(|r| match r.split_once('-') {
            Some((a, b)) => matches!((wd(a), wd(b)), (Some(a), Some(b)) if (d + 7 - a) % 7 <= (b + 7 - a) % 7),
            None => wd(r) == Some(d),
        })
    })
}
/// Adds or takes away one day (0 is Monday). None left means any day.
pub fn flip_day(s: &str, day: usize) -> String {
    let mut set = day_set(s);
    if let Some(d) = set.get_mut(day) {
        *d = !*d;
    }
    let names: Vec<&str> = (0..7).filter(|&i| set[i]).map(|i| &WEEKDAYS[(i + 1) % 7][..3]).collect();
    names.join(", ")
}
pub fn program_list(s: &str) -> impl Iterator<Item = String> + '_ {
    s.split(',').map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty())
        .map(|x| if x.ends_with(".exe") { x } else { x + ".exe" })
}

/// May this profile show now? `running` holds lower-case exe names. Without rules it always may.
pub fn may_show(p: &Profile, running: &[String], l: &Local) -> bool {
    (p.t(F::Programs).is_empty() || program_list(p.t(F::Programs)).any(|x| running.contains(&x)))
        && moment_match(p.t(F::Hours), p.t(F::Days), l)
}
/// The top-most profile whose rules put it ahead of the others now. One that takes turns with the rest and
/// only has hours or days keeps taking turns; an app that is open always comes first.
pub fn rule_match(c: &Config, waiting: &[u32]) -> Option<u32> {
    let turns = |p: &Profile| c.on(T::Rotation) && p.rotate && p.t(F::Programs).is_empty();
    c.profiles.iter().find(|p| p.has_rules() && !waiting.contains(&p.uid) && !turns(p)).map(|p| p.uid)
}

/// Next profile in the rotation after `cur`, leaving out those that may not show now.
pub fn next_in_rotation(c: &Config, cur: u32, shuffle: Option<u64>, waiting: &[u32]) -> Option<u32> {
    let v: Vec<u32> = c.profiles.iter().filter(|p| p.rotate && !waiting.contains(&p.uid)).map(|p| p.uid).collect();
    if v.is_empty() {
        return None;
    }
    let at = v.iter().position(|u| *u == cur);
    let step = match shuffle {
        Some(r) if v.len() > 2 && at.is_some() => 1 + (r % (v.len() as u64 - 1)) as usize,
        _ => 1,
    };
    Some(v[at.map_or(0, |i| (i + step) % v.len())])
}

/// Parses "Ctrl+Alt+H" into (Win32 modifier flags, virtual key).
pub fn parse_hotkey(s: &str) -> Option<(u32, u32)> {
    let (mut m, mut k) = (0, None);
    for part in s.split('+') {
        match part.trim().to_ascii_uppercase().as_str() {
            "ALT" | "OPTION" => m |= 1,
            "CTRL" | "CONTROL" => m |= 2,
            "SHIFT" => m |= 4,
            "WIN" | "CMD" | "COMMAND" => m |= 8,
            x if k.is_none() => {
                let b = x.as_bytes();
                k = Some(if b.len() == 1 && b[0].is_ascii_alphanumeric() {
                    b[0] as u32
                } else {
                    let n: u32 = x.strip_prefix('F')?.parse().ok()?;
                    (1..=24).contains(&n).then_some(0x6F + n)?
                });
            }
            _ => return None,
        }
    }
    let k = k?;
    (m & !4 != 0 || k >= 0x70).then_some((m, k))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;
    fn utc(l: Local) -> Option<i64> {
        Some((days_from_civil(l.y, l.mo, l.d) * 86400 + (l.h * 3600 + l.mi * 60 + l.s) as i64) * 1000)
    }
    fn ctx() -> Ctx {
        let local = Local { y: 2026, mo: 12, d: 26, h: 14, mi: 5, s: 9, wd: 6 };
        let now = utc(local).unwrap() + 250;
        Ctx { now_ms: now, local, connected_ms: now - 5000, started_ms: now - 9000, shown_ms: now - 130_000, refresh_ms: 30_000,
            uptime_s: 90_061, cpu: 7, ram: 42, battery: None, to_utc: utc }
    }
    #[test]
    fn tokens() {
        let c = ctx();
        for (a, b) in [
            ("{time} {TIME12}", "14:05 2:05 PM"), ("{date} {weekday} {month} {day} {year}", "2026-12-26 Saturday December 26 2026"),
            ("{cpu}/{ram}/{battery}", "7%/42%/AC power"), ("{uptime} {shown}", "1d 1h 2m"), ("{days:2027-01-01}", "6"),
            ("{since:2026-12-01}", "25"), ("{countdown:2026-12-26 15:10}", "1h 4m"), ("{countdown:2020-01-01}", "0m"),
            ("{nope} {", "{nope} {"), ("{{time}}", "{14:05}"), ("{days:bad}", "{days:bad}"), ("é{day}🎮", "é26🎮"), ("{random:x}", "x"),
        ] {
            assert_eq!(expand(a, &c), b);
        }
        for (t, _) in TOKENS {
            assert_ne!(expand(t, &c), t);
        }
    }
    #[test]
    fn dates() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11017);
        assert!(parse_date("2028-02-29").is_some());
        for s in ["2027-02-29", "2027-13-01", "2027-1", "x", "2027-01-01 24:00", "2027-01-01-01", "99999-01-01", ""] {
            assert!(parse_date(s).is_none(), "{s}");
        }
    }
    #[test]
    fn payload() {
        let mut p = Profile::default();
        for (f, v) in [(F::AppId, "123456789012345678"), (F::Name, "My \"app\""), (F::Details, "x"), (F::State, "ok \\ {time}"), (F::PartySize, "5"), (F::PartyMax, "2"),
            (F::LargeKey, "logo"), (F::B1Text, "Site"), (F::B1Url, "example.com/a"), (F::B2Text, "Bad"), (F::B2Url, "javascript://x"),
            (F::Start, "2027-01-01"), (F::End, "2026-01-01")] {
            p.set(f, v);
        }
        p.c = [1, 1, 5];
        let v = build(&p, &ctx());
        assert_eq!(v.warnings.len(), 3, "{:?}", v.warnings);
        let j = json::parse(v.json().as_bytes()).expect("valid json");
        assert_eq!(j.num("type"), Some(2.0));
        assert_eq!(j.text("state"), Some("ok \\ 14:05"));
        assert_eq!(j.text("name"), Some("My \"app\""));
        assert!(j.get("details").is_none());
        assert!(!v.json().contains("party"));
        p.c[0] = 0;
        assert!(build(&p, &ctx()).json().contains("\"size\":[5,5]"));
        assert!(v.json().contains("https://example.com/a"));
        assert!(json::parse(build(&Profile::default(), &ctx()).json().as_bytes()).is_some());
    }
    #[test]
    fn limits_and_timers() {
        let mut p = Profile::default();
        p.set(F::State, &"🎮".repeat(100));
        p.set(F::B1Text, &"é".repeat(40));
        p.set(F::B1Url, "a.b");
        p.set(F::Minutes, "1");
        p.c[2] = 7;
        let c = ctx();
        let v = build(&p, &c);
        assert_eq!(v.state.encode_utf16().count(), 128);
        assert_eq!(v.buttons[0].0.len(), 30);
        assert_eq!((v.start, v.end), (Some(c.now_ms - 10_000), Some(c.now_ms + 50_000)));
        // A countdown has only an end, except where Discord draws a bar, and stops when it is over.
        p.c[2] = 6;
        p.set(F::Minutes, "9");
        assert_eq!((build(&p, &c).start, build(&p, &c).end), (None, Some(c.shown_ms + 540_000)));
        p.c[0] = 1;
        assert_eq!(build(&p, &c).start, Some(c.shown_ms));
        p.set(F::LargeText, "third");
        assert!(build(&p, &c).json().contains(r#""assets":{"large_text":"third"}"#));
        assert_eq!(build(&p, &Ctx { now_ms: c.shown_ms + 540_000, ..c.clone() }).start, Some(NEVER));
        p.c[2] = 8;
        p.set(F::Elapsed, "627:17:36");
        assert_eq!(build(&p, &c).start, Some(c.shown_ms - 2_258_256_000));
        p.c[2] = 4;
        assert_eq!(build(&p, &c).start, utc(Local { h: 0, mi: 0, s: 0, ..c.local }));
    }
    #[test]
    fn rules() {
        let at = |h, wd| Local { h, wd, ..Default::default() };
        let hours = |s: &str, h: u32| moment_match(s, "", &at(h, 0));
        assert!(hours("9:00-17:00", 9) && !hours("9-17", 17) && !hours("9-17", 8) && hours("8-9, 17-18", 17));
        assert!(hours("22:00-02:00", 1) && hours("22:00-02:00", 22) && !hours("22:00-02:00", 2) && !hours("22:00-02:00", 12));
        assert!(hours("09:00-09:00", 3) && hours("0-24", 23) && !hours("x", 1));
        // Saturday night lasts into Sunday, and Sunday's own small hours aren't part of it.
        let night = |h, wd| moment_match("22:00-02:00", "Sat", &at(h, wd));
        assert!(night(23, 6) && night(1, 0) && !night(1, 6) && !night(23, 0));
        // Each day, alone, matches itself only; 0 is Monday here and Sunday in `Local`.
        for d in 0..7 {
            let s = flip_day("", d);
            for wd in 0..7 {
                assert_eq!(moment_match("", &s, &at(12, wd)), (wd as usize + 6) % 7 == d, "{s} {wd}");
            }
            assert_eq!(flip_day(&s, d), "");
        }
        assert_eq!(flip_day("Mon-Fri", 2), "Mon, Tue, Thu, Fri");
        assert_eq!(flip_day("Sat, sunday", 0), "Mon, Sat, Sun");
        assert_eq!(day_set("Fri-Mon"), [true, false, false, false, true, true, true]);
        assert_eq!((day_set(""), day_set("x, Mon-x")), ([false; 7], [false; 7]));
        let mut all = Profile::default();
        for d in 0..7 {
            let s = flip_day(all.t(F::Days), d);
            all.set(F::Days, &s);
            assert_eq!(all.has_rules(), d < 6);
        }
        let mut c = Config::default();
        c.profiles = (1..=4).map(|uid| Profile { uid, rotate: uid > 1, ..Default::default() }).collect();
        c.profiles[1].set(F::Programs, "Game, other.exe");
        c.profiles[2].set(F::Days, "Sat");
        let run = vec!["game.exe".to_string()];
        let waiting = |c: &Config, run: &[String], l: &Local| c.profiles.iter().filter(|p| !may_show(p, run, l)).map(|p| p.uid).collect::<Vec<_>>();
        assert_eq!(rule_match(&c, &waiting(&c, &run, &at(0, 6))), Some(2));
        assert_eq!(rule_match(&c, &waiting(&c, &[], &at(0, 6))), Some(3));
        assert_eq!(rule_match(&c, &waiting(&c, &[], &at(0, 1))), None);
        // While switching, a day only decides who takes part; an open app still comes first.
        c.t[T::Rotation as usize] = true;
        assert_eq!(rule_match(&c, &waiting(&c, &run, &at(0, 6))), Some(2));
        assert_eq!(rule_match(&c, &waiting(&c, &[], &at(0, 6))), None);
        assert_eq!(next_in_rotation(&c, 1, None, &[]), Some(2));
        assert_eq!(next_in_rotation(&c, 1, None, &[2, 3]), Some(4));
        assert_eq!(next_in_rotation(&c, 4, None, &[2, 3, 4]), None);
        assert_eq!(next_in_rotation(&c, 4, None, &[]), Some(2));
        for r in 0..9 {
            assert_ne!(next_in_rotation(&c, 3, Some(r), &[]), Some(3));
        }
    }
    #[test]
    fn hotkeys_and_urls() {
        assert_eq!(parse_hotkey("Ctrl+Alt+H"), Some((3, b'H' as u32)));
        assert_eq!(parse_hotkey("shift+f5"), Some((4, 0x74)));
        for s in ["", "H", "Shift+A", "Ctrl+", "Ctrl+A+B", "Ctrl+F25", "Ctrl+Foo"] {
            assert_eq!(parse_hotkey(s), None, "{s}");
        }
        assert_eq!(check_url("a.b", 99).as_deref(), Some("https://a.b"));
        for s in ["file://a.b/c", "https://", "https://a b.c", "ftp://a.b", "localhost", "https://.x"] {
            assert!(check_url(s, 99).is_none(), "{s}");
        }
    }
}
