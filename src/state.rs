//! What the app knows and decides, shared by the Windows and Mac interfaces.
use crate::lang::{tr, trf};
use crate::live::{self, Ctx};
use crate::model::*;
use crate::rpc::{self, Status, LINES};
use crate::sys;
use std::path::PathBuf;

/// How good or bad the status line is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone { Off, Good, Wait, Bad }

pub struct St {
    pub cfg: Config,
    pub path: PathBuf,
    pub instance: String,
    /// The profile being edited, and its unsaved copy.
    pub sel: u32,
    pub draft: Profile,
    pub on: bool,
    /// The status whose turn it is, and when the next one comes.
    pub turn: u32,
    pub turn_next: i64,
    /// Kept back by their own rules, and by Discord's limit.
    pub waiting: Vec<u32>,
    pub crowded: Vec<u32>,
    /// Those of `waiting` that only wait because another "Playing" status shows.
    pub doubled: Vec<u32>,
    pub away: bool,
    pub lines: [Line; LINES],
    pub started_ms: i64,
    pub note: Option<String>,
    pub cpu_prev: (u64, u64),
    pub cpu_at: i64,
    pub cpu: u32,
    pub next_uid: u32,
    /// While the user is changing the status whose turn it is, the others wait.
    pub hold: bool,
    /// Names of Discord applications, once the interface has looked them up.
    pub names: Vec<(String, String)>,
}

/// The Discord application used when a profile doesn't name its own. An application ID is public,
/// not a secret. The build can replace it: see DISCORD_APP_ID in the workflows.
pub const BUILT_IN_APP: &str = match option_env!("DISCORD_APP_ID") {
    Some(id) if !id.is_empty() => id,
    _ => "1586572416941948950",
};
/// One application per status on show at the same time, because Discord shows one status for each.
const APPS: [&str; LINES] = [BUILT_IN_APP, "1587235477000556576", "1587236521709281391"];

/// Who a line is for: one status, or all those that take turns.
#[derive(Clone, Copy, PartialEq)]
enum For { One(u32), Turns }

/// A line to Discord and the status it carries.
#[derive(Clone, Default)]
pub struct Line {
    whose: Option<For>,
    pub uid: Option<u32>,
    pub shown_ms: i64,
    pub connected_ms: i64,
    pub sessions: u32,
    pub status: Status,
}

impl St {
    pub fn ctx(&self, uid: u32) -> Ctx {
        let now = sys::now_ms();
        let line = self.line(uid);
        let connected = line.filter(|l| matches!(l.status, Status::Connected(_))).map(|l| l.connected_ms);
        Ctx {
            now_ms: now,
            local: sys::local_now(),
            connected_ms: connected.unwrap_or(now),
            started_ms: self.started_ms,
            shown_ms: line.map_or(now, |l| l.shown_ms),
            refresh_ms: self.refresh_ms(),
            uptime_s: sys::uptime_s(),
            cpu: self.cpu,
            ram: sys::ram_percent(),
            battery: sys::battery(),
            to_utc: sys::to_utc,
        }
    }
    pub fn refresh_ms(&self) -> i64 {
        self.cfg.number(G::RefreshSecs, 30, 15, 86_400) as i64 * 1000
    }
    pub fn rotate_ms(&self) -> i64 {
        self.cfg.number(G::RotateSecs, 60, MIN_EVERY, 86_400) as i64 * 1000
    }
    pub fn profile(&self, uid: u32) -> Option<&Profile> {
        self.cfg.profiles.iter().find(|p| p.uid == uid)
    }
    pub fn index(&self, uid: u32) -> usize {
        self.cfg.profiles.iter().position(|p| p.uid == uid).unwrap_or(0)
    }
    pub fn sample_cpu(&mut self) {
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
    /// Applications whose name is needed but not known yet.
    pub fn unnamed(&self) -> Vec<String> {
        let list = self.cfg.profiles.iter().filter(|p| p.mode != Mode::Off && p.uid != self.sel).chain([&self.draft]);
        list.map(St::app_id).filter(|id| !id.is_empty() && self.name_of(id).is_none()).map(String::from).collect()
    }
    /// Copies the edited profile back and writes the settings file.
    pub fn save(&mut self) {
        let i = self.index(self.sel);
        let old = std::mem::replace(&mut self.cfg.profiles[i], self.draft.clone());
        for f in [F::SmallKey, F::LargeKey] {
            let k = self.draft.t(f).to_string();
            // Only a new one: a picture taken out of the picker may still be on a card.
            if k == old.t(f) {
                continue;
            }
            if !k.contains("://") || live::check_url(&k, 256).is_some() {
                self.cfg.keep_image(&k);
            }
        }
        if let Err(e) = sys::save(&self.path, &write_config(&self.cfg)) {
            self.note = Some(trf("Couldn't save the settings: {0}", &[&e.to_string()]));
        }
    }
    pub fn select(&mut self, uid: u32) {
        if let Some(p) = self.profile(uid).cloned() {
            self.sel = uid;
            self.draft = p;
        }
    }
    pub fn add(&mut self, mut p: Profile, after: usize) -> bool {
        if self.cfg.profiles.len() >= MAX_PROFILES {
            return false;
        }
        p.uid = self.next_uid;
        p.mode = Mode::Off;
        self.next_uid += 1;
        let uid = p.uid;
        self.cfg.profiles.insert((after + 1).min(self.cfg.profiles.len()), p);
        self.select(uid);
        true
    }
    pub fn app_id(p: &Profile) -> &str {
        let id = p.t(F::AppId);
        let id = if id.is_empty() { BUILT_IN_APP } else { id };
        if (15..=22).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()) { id } else { "" }
    }

    /// The line that carries this status now.
    fn line(&self, uid: u32) -> Option<&Line> {
        self.lines.iter().find(|l| l.uid == Some(uid))
    }
    /// How the connection is doing, for one status or for the app as a whole.
    pub fn status_of(&self, uid: Option<u32>) -> &Status {
        &uid.and_then(|u| self.line(u)).unwrap_or(&self.lines[0]).status
    }
    fn turns(&self) -> impl Iterator<Item = &Profile> {
        self.cfg.profiles.iter().filter(|p| p.mode == Mode::Turn)
    }

    /// What Discord gets for a status on a line, or None while there is nothing to show.
    fn content(&mut self, p: &Profile, line: usize, app: &str, wake: &mut Vec<i64>) -> Option<String> {
        let now = sys::now_ms();
        if live::is_live(p) {
            self.sample_cpu();
            let r = self.refresh_ms();
            wake.push(r - now.rem_euclid(r) + 20);
        }
        let mut v = live::build(p, &self.ctx(p.uid));
        match p.c[C::Time as usize] {
            4 => {
                let l = sys::local_now();
                wake.push((86_400 - (l.h * 3600 + l.mi * 60 + l.s) as i64) * 1000 + 1000);
            }
            5..=7 => wake.extend(v.end.map(|e| e - now + 50)),
            _ => {}
        }
        if v.blank() {
            return None;
        }
        if line > 0 || app != St::app_id(p) {
            let name = self.name_of(St::app_id(p)).unwrap_or("").to_string();
            v.name_apart(&name, line);
        }
        Some(v.json())
    }
    /// The application for a status: its own, or else a built-in one, but never one already in use.
    fn pick_app(p: &Profile, used: &[String], line: usize) -> String {
        let own = St::app_id(p);
        let free = |a: &str| !used.iter().any(|u| u == a);
        if own.is_empty() || (free(own) && (own != BUILT_IN_APP || line == 0)) {
            return own.into();
        }
        std::iter::once(APPS[line]).chain(APPS).find(|a| free(a)).unwrap_or("").into()
    }

    /// Works out what should be shown, tells the connections, and returns when to look again.
    pub fn evaluate(&mut self) -> Option<i64> {
        let now = sys::now_ms();
        let mut wake: Vec<i64> = Vec::new();
        // Which statuses may show now. Worked out even while hidden, because the window tells the user.
        self.waiting.clear();
        self.crowded.clear();
        self.doubled.clear();
        if self.cfg.profiles.iter().any(|p| p.has_rules()) {
            let need = self.cfg.profiles.iter().any(|p| !p.t(F::Programs).is_empty());
            let running = if need { sys::running() } else { Vec::new() };
            let l = sys::local_now();
            self.waiting.extend(self.cfg.profiles.iter().filter(|p| !live::may_show(p, &running, &l)).map(|p| p.uid));
            wake.push(if need { 4_000 } else { 10_000 });
        }
        if !self.on {
            for (i, l) in self.lines.iter_mut().enumerate() {
                (l.whose, l.uid) = (None, None);
                rpc::off(i);
            }
            return None;
        }
        let away_min = self.cfg.number(G::IdleMinutes, 0, 0, 100_000);
        self.away = away_min > 0 && sys::idle_s() as u64 >= away_min * 60;
        if away_min > 0 {
            wake.push(10_000);
        }
        self.one_playing();
        self.take_turns(now, &mut wake);
        self.share_lines();

        let mut used: Vec<String> = Vec::new();
        for i in 0..LINES {
            let uid = match self.lines[i].whose { Some(For::One(u)) => Some(u), Some(For::Turns) => Some(self.turn), None => None };
            if self.lines[i].uid != uid {
                (self.lines[i].uid, self.lines[i].shown_ms) = (uid, now);
            }
            let p = uid.and_then(|u| self.profile(u)).cloned();
            // The first line stays connected even with nothing to show, to know who the user is.
            if p.is_none() && i > 0 {
                rpc::off(i);
                continue;
            }
            let app = St::pick_app(p.as_ref().unwrap_or(&Profile::default()), &used, i);
            let text = p.and_then(|p| self.content(&p, i, &app, &mut wake));
            rpc::set(i, &app, self.cfg.s[S::Pipe as usize], text.filter(|_| !self.away));
            used.push(app);
        }
        wake.into_iter().min().map(|w| w.clamp(250, 6 * 3_600_000))
    }
    /// Discord shows a single "Playing" card, whatever the application or the name. The first one that is
    /// on gets it. Those that take turns share a card already, so they only wait if one is on.
    fn one_playing(&mut self) {
        let playing = |m: Mode| self.cfg.profiles.iter().filter(move |p| p.mode == m && p.c[C::Type as usize] == 0 && !St::is_blank(p)).map(|p| p.uid).filter(|u| !self.waiting.contains(u));
        let mut on = playing(Mode::On);
        if on.next().is_some() {
            self.doubled = on.chain(playing(Mode::Turn)).collect();
            self.waiting.extend(&self.doubled);
        }
    }
    /// Moves on to the next status when the time of the current one is up.
    fn take_turns(&mut self, now: i64, wake: &mut Vec<i64>) {
        let can = |s: &St, u: u32| s.turns().any(|p| p.uid == u) && !s.waiting.contains(&u);
        let count = self.turns().filter(|p| !self.waiting.contains(&p.uid)).count();
        if count == 0 {
            return;
        }
        if self.hold && self.turn == self.sel {
            self.turn_next = now + self.rotate_ms();
        }
        if now >= self.turn_next || self.turn_next - now > self.rotate_ms() || !can(self, self.turn) {
            let shuffle = self.cfg.on(T::Shuffle).then(|| (now as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 33);
            self.turn = live::next_in_rotation(&self.cfg, self.turn, shuffle, &self.waiting).unwrap_or(self.turn);
            self.turn_next = now + self.rotate_ms();
        }
        if count > 1 {
            wake.push(self.turn_next - now);
        }
    }
    /// Gives the lines to the first statuses of the list that are on, and to those that take turns.
    /// A status keeps its line for as long as it shows, so that the others never disturb it.
    fn share_lines(&mut self) {
        let free = |p: &&Profile| !self.waiting.contains(&p.uid);
        let mut want: Vec<For> = self.cfg.profiles.iter().filter(|p| p.mode == Mode::On).filter(free).map(|p| For::One(p.uid)).collect();
        if self.turns().any(|p| free(&p)) {
            want.push(For::Turns);
        }
        for w in want.split_off(want.len().min(LINES)) {
            match w {
                For::One(u) => self.crowded.push(u),
                For::Turns => self.crowded.extend(self.cfg.profiles.iter().filter(|p| p.mode == Mode::Turn).map(|p| p.uid)),
            }
        }
        for l in &mut self.lines {
            l.whose = l.whose.filter(|w| want.contains(w));
        }
        for w in want {
            if !self.lines.iter().any(|l| l.whose == Some(w)) {
                if let Some(l) = self.lines.iter_mut().find(|l| l.whose.is_none()) {
                    l.whose = Some(w);
                }
            }
        }
    }

    /// While the status whose turn it is is being changed, the others wait; afterwards its turn starts over.
    pub fn set_hold(&mut self, on: bool) {
        self.hold = on;
        if !on && self.turn == self.sel {
            self.turn_next = sys::now_ms() + self.rotate_ms();
        }
    }
    /// A few words about Discord as a whole. Longer explanations are in `problems`.
    pub fn status_line(&self) -> (String, Tone) {
        let shown = || self.lines.iter().filter(|l| l.uid.and_then(|u| self.profile(u)).map_or(false, |p| !St::is_blank(p)));
        let (text, tone) = if !self.on {
            ("Paused", Tone::Off)
        } else {
            match self.status_of(None) {
                _ if shown().any(|l| matches!(l.status, Status::Connected(_))) => if self.away { ("Hidden while you're away", Tone::Off) } else { ("Live on Discord", Tone::Good) },
                Status::Failed(_) => ("Not showing", Tone::Bad),
                Status::Off | Status::Connecting => ("Connecting to Discord", Tone::Wait),
                Status::Waiting => ("Waiting for Discord to open", Tone::Wait),
                Status::Connected(_) if self.lines.iter().any(|l| l.uid.is_some()) => ("Empty status", Tone::Off),
                Status::Connected(_) => ("Nothing is on", Tone::Off),
            }
        };
        (tr(text).into(), tone)
    }
    fn is_blank(p: &Profile) -> bool {
        [F::Name, F::Details, F::State, F::LargeKey].iter().all(|&f| p.t(f).is_empty())
    }
    /// Everything that stops the status from looking the way the user wrote it.
    pub fn problems(&self, warnings: &[String]) -> Vec<String> {
        let mut v: Vec<String> = self.note.iter().cloned().collect();
        if let Status::Failed(e) = self.status_of(Some(self.sel)) {
            v.push(tr(e).into());
        }
        if self.on && self.doubled.contains(&self.sel) {
            v.push(tr("Discord shows only one Playing status at a time. Choose another activity here, or turn off the other one.").into());
        }
        if self.on && self.crowded.contains(&self.sel) {
            v.push(tr("No room: 3 at most").into());
        }
        if St::app_id(&self.draft).is_empty() {
            v.push(tr("That Discord app ID doesn't look right. It should be 17 to 20 digits.").into());
        }
        v.extend_from_slice(warnings);
        v
    }

    /// Everything as it should be right after launch.
    pub fn new(path: PathBuf, instance: String, cfg: Config) -> St {
        let now = sys::now_ms();
        let first = cfg.profiles.iter().find(|p| p.mode != Mode::Off).unwrap_or(&cfg.profiles[0]).uid;
        let turn = cfg.profiles.iter().find(|p| p.mode == Mode::Turn).map_or(0, |p| p.uid);
        let mut s = St {
            path, instance, sel: 0, draft: Profile::default(), on: cfg.on(T::ShowOnLaunch), turn, turn_next: 0,
            waiting: Vec::new(), crowded: Vec::new(), doubled: Vec::new(), away: false, lines: Default::default(), started_ms: now, note: None,
            cpu_prev: sys::cpu_times(), cpu_at: now, cpu: 0, next_uid: cfg.profiles.len() as u32 + 1,
            hold: false, names: Vec::new(), cfg,
        };
        s.turn_next = now + s.rotate_ms();
        s.select(first);
        s
    }
    /// Takes in what the connections report. True when a new session needs its first status.
    pub fn connection_changed(&mut self) -> bool {
        let (mut fresh, mut note) = (false, None);
        for (i, l) in self.lines.iter_mut().enumerate() {
            let complaint;
            (l.status, complaint) = rpc::status(i);
            note = note.or(complaint);
            let n = rpc::sessions(i);
            if n != l.sessions && matches!(l.status, Status::Connected(_)) {
                (l.sessions, l.connected_ms, fresh) = (n, sys::now_ms(), true);
            }
        }
        self.note = note.map(|n| format!("Discord: {n}"));
        fresh
    }

    // Actions of the profile list, by position.
    pub fn select_row(&mut self, n: usize) {
        self.save();
        if let Some(u) = self.cfg.profiles.get(n).map(|p| p.uid) {
            self.select(u);
        }
    }
    pub fn set_mode(&mut self, n: usize, mode: Mode) {
        self.save();
        if let Some(p) = self.cfg.profiles.get_mut(n) {
            p.mode = mode;
            if p.uid == self.sel {
                self.draft.mode = mode;
            }
            if mode != Mode::Off {
                self.on = true;
                self.note = None;
            }
        }
        self.save();
    }
    /// The switch of a row.
    pub fn flip_row(&mut self, n: usize) {
        if let Some(m) = self.cfg.profiles.get(n).map(|p| p.mode) {
            self.set_mode(n, if m == Mode::Off { Mode::On } else { Mode::Off });
        }
    }
    /// Switches this one on and all the others off.
    pub fn show_only(&mut self, n: usize) {
        self.save();
        if n < self.cfg.profiles.len() {
            self.cfg.profiles.iter_mut().for_each(|p| p.mode = Mode::Off);
            self.draft.mode = Mode::Off;
            self.set_mode(n, Mode::On);
        }
    }
    /// Moves a profile so that it ends up before the one now at `to`.
    pub fn move_row(&mut self, from: usize, to: usize) {
        self.save();
        let to = if to > from { to - 1 } else { to };
        if from < self.cfg.profiles.len() && to < self.cfg.profiles.len() {
            let p = self.cfg.profiles.remove(from);
            self.cfg.profiles.insert(to, p);
        }
        self.save();
    }
    pub fn duplicate(&mut self) {
        self.save();
        let p = self.draft.clone();
        let i = self.index(self.sel);
        self.add(p, i);
        self.save();
    }
    /// Deletes the selected profile, unless it is the only one.
    pub fn delete(&mut self) {
        if self.cfg.profiles.len() < 2 {
            return;
        }
        let i = self.index(self.sel);
        self.cfg.profiles.remove(i);
        let next = self.cfg.profiles[i.min(self.cfg.profiles.len() - 1)].uid;
        self.select(next);
        self.save();
    }
    pub fn new_profile(&mut self) {
        self.save();
        let mut p = Config::default().profiles.remove(0);
        p.set(F::AppId, &self.draft.f[F::AppId as usize].clone());
        let i = self.index(self.sel);
        self.add(p, i);
        self.save();
    }
    /// Adds the profiles in a file's text; false if it isn't a format we know.
    pub fn import(&mut self, text: &str, name: &str) -> bool {
        let list = match read_crp(text) {
            Some(p) => vec![p],
            None if text.contains("[profile]") => read_config(text).profiles,
            None => return false,
        };
        self.save();
        for mut p in list {
            if p.t(F::Title).is_empty() {
                p.set(F::Title, name);
            }
            self.add(p, usize::MAX - 1);
        }
        self.save();
        true
    }
    /// Puts the changes made so far into effect.
    pub fn apply(&mut self) {
        self.note = None;
        self.save();
    }
    /// The next one in turn. If none take turns, the one that is on makes way for the next in the list.
    pub fn next_profile(&mut self) {
        self.on = true;
        if self.turns().next().is_some() {
            self.turn = live::next_in_rotation(&self.cfg, self.turn, None, &self.waiting).unwrap_or(self.turn);
            self.turn_next = sys::now_ms() + self.rotate_ms();
            return;
        }
        let (list, len) = (&self.cfg.profiles, self.cfg.profiles.len());
        let now = list.iter().position(|p| p.mode == Mode::On);
        let next = (1..=len).map(|k| (now.unwrap_or(len - 1) + k) % len).find(|i| list[*i].mode == Mode::Off);
        if let Some(next) = next {
            if let Some(now) = now {
                self.set_mode(now, Mode::Off);
            }
            self.set_mode(next, Mode::On);
        }
    }
    /// Flips a setting; anything the system must do about it is up to the caller.
    pub fn flip(&mut self, t: T) {
        self.cfg.t[t as usize] = !self.cfg.on(t);
    }
    pub fn set_every(&mut self, secs: u64) {
        self.cfg.g[G::RotateSecs as usize] = secs.clamp(MIN_EVERY, 86_400).to_string();
        self.turn_next = sys::now_ms() + self.rotate_ms();
        self.save();
    }
}

impl St {
    pub fn buttons(&self) -> Vec<String> {
        [F::B1Text, F::B2Text].iter().map(|&f| self.draft.t(f).to_string()).filter(|b| !b.is_empty()).collect()
    }
    /// Everything that can be set about the edited status, with its present value.
    pub fn overview(&self) -> [(&'static str, String); 7] {
        let d = &self.draft;
        let or = |v: String, none: &'static str| if v.is_empty() { tr(none).to_string() } else { v };
        let file = |f: F| or(d.t(f).split('?').next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string(), "None");
        let days = live::day_set(d.t(F::Days));
        let some = if days == [true; 7] { String::new() } else { (0..7).filter(|i| days[*i]).map(|i| tr(live::short_day(i))).collect::<Vec<_>>().join(" ") };
        let when: Vec<String> = [d.t(F::Programs).to_string(), d.t(F::Hours).to_string(), some].into_iter().filter(|x| !x.is_empty()).collect();
        [("Activity", tr(TYPES[d.c[0]]).into()), ("Picture", file(F::LargeKey)), ("Small picture", file(F::SmallKey)), ("Timer", tr(TIMES[d.c[2]]).into()),
            ("Buttons", or(self.buttons().join(", "), "None")), ("When it shows", or(when.join(", "), "Any time")), ("More", String::new())]
    }
    /// Whether the edited status can show now, in words.
    pub fn may_show_text(&self) -> &'static str {
        if !self.draft.has_rules() {
            tr("No condition: it can show at any time.")
        } else if self.waiting.contains(&self.sel) {
            tr("Right now: no, it waits.")
        } else {
            tr("Right now: yes, it can show.")
        }
    }
    /// The short text next to the user's name in the member list.
    pub fn member_text(&self, v: &live::View) -> String {
        let line = [&v.name, &v.details, &v.state][v.display.min(2)];
        let line = if !line.is_empty() { line } else if !v.name.is_empty() { &v.name } else { self.app_name() };
        trf("Without a custom status: {0}", &[&format!("{} {line}", tr(TYPES[v.kind.min(3)]))])
    }
    /// What Discord shows when the name is left blank: the application's own name.
    pub fn app_name(&self) -> &str {
        self.name_of(St::app_id(&self.draft)).unwrap_or("...")
    }
    fn name_of(&self, id: &str) -> Option<&str> {
        if APPS.contains(&id) { Some("PresenceLoop") } else { self.names.iter().find(|n| n.0 == id).map(|n| n.1.as_str()) }
    }
}

/// A status in the list. `turn` is set on the one whose turn it is, if others follow.
pub struct Row { pub title: String, pub sub: String, pub image: String, pub app: String, pub mode: Mode, pub live: bool, pub turn: bool, pub last: bool }

impl St {
    /// Is the time of the current turn running?
    pub fn rotating(&self) -> bool {
        self.lines.iter().any(|l| l.whose == Some(For::Turns)) && self.turns().filter(|p| !self.waiting.contains(&p.uid)).count() > 1
    }
    pub fn row(&self, n: usize) -> Option<Row> {
        let p = self.cfg.profiles.get(n)?;
        let p = if p.uid == self.sel { &self.draft } else { p };
        let line = self.line(p.uid);
        let live = line.map_or(false, |l| matches!(l.status, Status::Connected(_))) && !self.away && !St::is_blank(p) && !St::app_id(p).is_empty();
        let turn = self.turn == p.uid && line.is_some() && self.rotating();
        let sub = if p.mode == Mode::Off {
            tr("Off").into()
        } else if !self.on {
            tr("Paused").into()
        } else if self.doubled.contains(&p.uid) || self.crowded.contains(&p.uid) {
            tr("Not showing").into()
        } else if self.waiting.contains(&p.uid) {
            if !p.t(F::Programs).is_empty() {
                trf("With {0}", &[p.t(F::Programs)])
            } else {
                let days: Vec<&str> = p.t(F::Days).split(',').map(|d| tr(d.trim())).collect();
                format!("{} {}", days.join(" "), p.t(F::Hours)).trim().to_string()
            }
        } else if line.is_some() && St::is_blank(p) {
            tr("Empty status").into()
        } else if live && turn && !(self.hold && self.sel == p.uid) {
            trf("Live, {0}", &[&clock(self.turn_next - sys::now_ms() + 999)])
        } else if live {
            tr("Live").into()
        } else if line.is_some() {
            tr(if St::app_id(p).is_empty() || matches!(self.status_of(Some(p.uid)), Status::Failed(_)) { "Not showing" } else if self.away { "Hidden while you're away" } else { "Waiting for Discord" }).into()
        } else if !self.cfg.on(T::Shuffle) && live::next_in_rotation(&self.cfg, self.turn, None, &self.waiting) == Some(p.uid) {
            tr("Next").into()
        } else {
            tr("In turn").into()
        };
        Some(Row { title: p.title().into(), sub, image: p.t(F::LargeKey).into(), app: St::app_id(p).into(), mode: p.mode, live, turn, last: n + 1 == self.cfg.profiles.len() })
    }
}

pub fn clock(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

