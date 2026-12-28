//! What the app knows and decides, shared by the Windows and Mac interfaces.
use crate::lang::{tr, trf};
use crate::live::{self, Ctx};
use crate::model::*;
use crate::rpc::{self, Status};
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
    pub page: u8,
    pub on: bool,
    /// What the user picked, where the rotation is, and what is actually shown.
    pub base: u32,
    /// The rule that matches now, and one the user overruled by picking something else.
    pub rule: Option<u32>,
    pub overruled: Option<u32>,
    /// Profiles whose rules keep them hidden now, and one the user chose to show all the same.
    pub waiting: Vec<u32>,
    pub forced: Option<u32>,
    pub rot: u32,
    pub rot_next: i64,
    pub active: Option<u32>,
    pub away: bool,
    pub shown_ms: i64,
    pub started_ms: i64,
    pub connected_ms: i64,
    pub sessions: u32,
    pub status: Status,
    pub note: Option<String>,
    pub cpu_prev: (u64, u64),
    pub cpu_at: i64,
    pub cpu: u32,
    pub next_uid: u32,
    /// While the user is changing the status that is showing, the rotation waits.
    pub hold: bool,
    /// Names of Discord applications, once the interface has looked them up.
    pub names: Vec<(String, String)>,
    pub pins: [Pin; PINS],
}

/// The Discord application used when a profile doesn't name its own. An application ID is public,
/// not a secret. The build can replace it: see DISCORD_APP_ID in the workflows.
pub const BUILT_IN_APP: &str = match option_env!("DISCORD_APP_ID") {
    Some(id) if !id.is_empty() => id,
    _ => "1586572416941948950",
};
/// One application per status on show at the same time, because Discord shows one status for each.
const APPS: [&str; rpc::LINES] = [BUILT_IN_APP, "1587235477000556576", "1587236521709281391"];
/// How many statuses can always be shown, besides the one chosen or in turn.
pub const PINS: usize = rpc::LINES - 1;

/// The line of a status that is always shown.
#[derive(Clone, Default)]
pub struct Pin {
    pub uid: Option<u32>,
    /// Not kept back by its rules and not empty.
    pub visible: bool,
    pub shown_ms: i64,
    pub connected_ms: i64,
    pub sessions: u32,
    pub status: Status,
}

impl St {
    pub fn ctx(&self, uid: u32) -> Ctx {
        let now = sys::now_ms();
        let pin = self.pin(uid);
        let connected = pin.map_or(self.connected_ms, |p| p.connected_ms);
        let shown = pin.filter(|p| p.visible).map(|p| p.shown_ms).or(Some(self.shown_ms).filter(|_| self.active == Some(uid)));
        Ctx {
            now_ms: now,
            local: sys::local_now(),
            connected_ms: if matches!(self.status_of(uid), Status::Connected(_)) { connected } else { now },
            started_ms: self.started_ms,
            shown_ms: shown.unwrap_or(now),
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
        let list = self.cfg.profiles.iter().filter(|p| p.pin && p.uid != self.sel).chain([&self.draft]);
        list.map(St::app_id).filter(|id| !id.is_empty() && self.name_of(id).is_none()).map(String::from).collect()
    }
    /// Copies the edited profile back and writes the settings file.
    pub fn save(&mut self) {
        let i = self.index(self.sel);
        let old = std::mem::replace(&mut self.cfg.profiles[i], self.draft.clone());
        // New rules count at once, whatever was picked by hand before.
        if [F::Programs, F::Hours, F::Days].iter().any(|&f| old.t(f) != self.draft.t(f)) {
            self.overruled = None;
            self.forced = self.forced.filter(|u| *u != self.sel);
        }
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
        self.cfg.base = self.index(self.base);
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
        p.pin = false;
        self.next_uid += 1;
        let uid = p.uid;
        self.cfg.profiles.insert((after + 1).min(self.cfg.profiles.len()), p);
        self.select(uid);
        true
    }
    /// Makes a profile the chosen one right now.
    pub fn show(&mut self, uid: u32) {
        if self.pinned(uid) {
            // Already there; at most its rules keep it back.
            self.forced = Some(uid);
            return;
        }
        self.base = uid;
        self.rot = uid;
        self.rot_next = sys::now_ms() + self.rotate_ms();
        self.active = None;
        self.overruled = self.rule.filter(|r| *r != uid);
        self.forced = Some(uid);
    }
    pub fn app_id(p: &Profile) -> &str {
        let id = p.t(F::AppId);
        let id = if id.is_empty() { BUILT_IN_APP } else { id };
        if (15..=22).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()) { id } else { "" }
    }

    fn pinned(&self, uid: u32) -> bool {
        self.profile(uid).map_or(false, |p| p.pin)
    }
    fn pin(&self, uid: u32) -> Option<&Pin> {
        self.pins.iter().find(|p| p.uid == Some(uid))
    }
    /// The connection that carries this status, or would.
    fn status_of(&self, uid: u32) -> &Status {
        self.pin(uid).map_or(&self.status, |p| &p.status)
    }
    /// Is this one of the statuses to show now? It may still be waiting for Discord.
    pub fn chosen(&self, uid: u32) -> bool {
        self.on && (self.active == Some(uid) || self.pin(uid).map_or(false, |p| p.visible))
    }
    /// Can this one be shown always, or is there no room left?
    pub fn can_pin(&self, uid: u32) -> bool {
        self.cfg.profiles.iter().filter(|p| p.pin && p.uid != uid).count() < PINS
    }
    pub fn toggle_pin(&mut self, n: usize) {
        self.save();
        let Some((uid, pin)) = self.cfg.profiles.get(n).map(|p| (p.uid, p.pin)) else { return };
        if pin || self.can_pin(uid) {
            self.cfg.profiles[n].pin = !pin;
            if uid == self.sel {
                self.draft.pin = !pin;
            }
            self.save();
        }
    }
    /// Statuses that neither the rules nor the loop may pick: they must wait, or are always there.
    fn skipped(&self) -> Vec<u32> {
        let pins = self.cfg.profiles.iter().filter(|p| p.pin).map(|p| p.uid);
        self.waiting.iter().copied().chain(pins).collect()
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
    /// Keeps the statuses that are always shown on lines of their own. Returns their applications.
    fn show_pins(&mut self, wake: &mut Vec<i64>) -> Vec<String> {
        let now = sys::now_ms();
        let list: Vec<Profile> = self.cfg.profiles.iter().filter(|p| p.pin).take(PINS).cloned().collect();
        // A status keeps its line for as long as it is pinned, so the others never disturb it.
        for pin in &mut self.pins {
            pin.uid = pin.uid.filter(|u| list.iter().any(|p| p.uid == *u));
        }
        for p in &list {
            if self.pin(p.uid).is_none() {
                if let Some(free) = self.pins.iter_mut().find(|x| x.uid.is_none()) {
                    (free.uid, free.visible) = (Some(p.uid), false);
                }
            }
        }
        let mut used = Vec::new();
        for i in 0..PINS {
            let line = i + 1;
            let Some(p) = list.iter().find(|p| self.pins[i].uid == Some(p.uid)) else {
                self.pins[i].visible = false;
                rpc::off(line);
                continue;
            };
            let app = St::pick_app(p, &used, line);
            let visible = !self.waiting.contains(&p.uid) || self.forced == Some(p.uid);
            if visible && !self.pins[i].visible {
                // The same moment as the one chosen, if it only changes lines.
                self.pins[i].shown_ms = if self.active == Some(p.uid) { self.shown_ms } else { now };
            }
            self.pins[i].visible = visible;
            let text = if visible { self.content(p, line, &app, wake) } else { None };
            rpc::set(line, &app, self.cfg.s[S::Pipe as usize], text.filter(|_| !self.away));
            used.push(app);
        }
        used
    }

    /// Works out what should be shown, tells the connection thread, and returns when to look again.
    pub fn evaluate(&mut self) -> Option<i64> {
        let now = sys::now_ms();
        let c = &self.cfg;
        let mut wake: Vec<i64> = Vec::new();
        // Which statuses may show now. Worked out even while hidden, because the window tells the user.
        self.waiting.clear();
        let rules = c.profiles.iter().any(|p| p.has_rules());
        let need = c.profiles.iter().any(|p| !p.t(F::Programs).is_empty());
        if rules {
            let running = if need { sys::running() } else { Vec::new() };
            let l = sys::local_now();
            self.waiting.extend(c.profiles.iter().filter(|p| !live::may_show(p, &running, &l)).map(|p| p.uid));
        }
        if !self.on {
            self.active = None;
            self.pins.iter_mut().for_each(|p| p.visible = false);
            (0..rpc::LINES).for_each(rpc::off);
            return None;
        }
        if rules {
            wake.push(if need { 4_000 } else { 10_000 });
        }
        // Once its moment has come, the rules take over again.
        self.forced = self.forced.filter(|u| self.waiting.contains(u));
        let away_min = self.cfg.number(G::IdleMinutes, 0, 0, 100_000);
        self.away = away_min > 0 && sys::idle_s() as u64 >= away_min * 60;
        if away_min > 0 {
            wake.push(10_000);
        }
        let used = self.show_pins(&mut wake);
        let c = &self.cfg;
        let waiting = &self.skipped();
        self.rule = live::rule_match(c, waiting);
        // A hand-picked profile stays until the situation that triggered the rule changes.
        if self.rule != self.overruled {
            self.overruled = None;
        }
        let mut target = self.rule.filter(|_| self.overruled.is_none());
        let forced = self.forced.filter(|u| !self.pinned(*u));
        let free = |u: u32| !waiting.contains(&u) || forced == Some(u);
        if c.on(T::Rotation) && c.profiles.iter().any(|p| p.rotate && free(p.uid)) {
            if self.hold && self.rot == self.sel && self.profile(self.rot).is_some() {
                self.rot_next = now + self.rotate_ms();
            }
            if now >= self.rot_next || self.rot_next - now > self.rotate_ms() || self.profile(self.rot).is_none() || !free(self.rot) {
                let shuffle = c.on(T::Shuffle).then(|| (now as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 33);
                self.rot = live::next_in_rotation(c, self.rot, shuffle, waiting).unwrap_or(self.rot);
                self.rot_next = now + self.rotate_ms();
            }
            target = target.or(Some(self.rot));
            wake.push(self.rot_next - now);
        }
        let Some(target) = target.or(Some(self.base).filter(|u| free(*u))) else {
            // Every rule says no, or only pinned ones are left. Stay connected to show who the user is.
            self.active = None;
            let app = St::pick_app(self.profile(self.base).unwrap_or(&self.draft), &used, 0);
            rpc::set(0, &app, self.cfg.s[S::Pipe as usize], None);
            return wake.into_iter().min().map(|w| w.clamp(250, 6 * 3_600_000));
        };
        if self.active != Some(target) {
            self.active = Some(target);
            self.shown_ms = now;
        }
        let Some(p) = self.profile(target).cloned() else { return None };
        let app = St::pick_app(&p, &used, 0);
        let text = self.content(&p, 0, &app, &mut wake);
        rpc::set(0, &app, self.cfg.s[S::Pipe as usize], text.filter(|_| !self.away));
        wake.into_iter().min().map(|w| w.clamp(250, 6 * 3_600_000))
    }

    /// `evaluate`, and lets the window follow the status that is showing unless something is being changed.
    pub fn tick(&mut self) -> Option<i64> {
        let before = self.active;
        let next = self.evaluate();
        if let Some(a) = self.active.filter(|_| self.active != before && before == Some(self.sel) && !self.hold && !self.draft.pin) {
            self.save();
            self.select(a);
        }
        next
    }
    /// While the status that is showing is being changed, the rotation waits; afterwards its turn starts over.
    pub fn set_hold(&mut self, on: bool) {
        self.hold = on;
        if !on && self.rot == self.sel {
            self.rot_next = sys::now_ms() + self.rotate_ms();
        }
    }
    /// A few words for the bottom of the window. Longer explanations are in `problems`.
    pub fn status_line(&self) -> (String, Tone) {
        let (text, tone) = if !self.on {
            ("Hidden", Tone::Off)
        } else {
            let sel = self.sel;
            match self.status_of(sel) {
                _ if self.pin(sel).map(|_| sel).or(self.active).and_then(|u| self.profile(u)).map_or(false, |p| St::app_id(p).is_empty()) => ("Not showing", Tone::Bad),
                Status::Failed(_) => ("Not showing", Tone::Bad),
                Status::Off | Status::Connecting => ("Connecting to Discord", Tone::Wait),
                Status::Waiting => ("Waiting for Discord to open", Tone::Wait),
                Status::Connected(_) if self.away => ("Hidden while you're away", Tone::Off),
                Status::Connected(_) if self.chosen(sel) && self.is_blank() => ("Empty status", Tone::Off),
                Status::Connected(_) if self.chosen(sel) => ("Live on Discord", Tone::Good),
                Status::Connected(_) if self.waiting.contains(&self.sel) => ("Waiting for its app, hours or days", Tone::Wait),
                Status::Connected(_) => ("Not the one showing", Tone::Off),
            }
        };
        (tr(text).into(), tone)
    }
    fn is_blank(&self) -> bool {
        [F::Name, F::Details, F::State, F::LargeKey].iter().all(|&f| self.draft.t(f).is_empty())
    }
    /// Everything that stops the status from looking the way the user wrote it.
    pub fn problems(&self, warnings: &[String]) -> Vec<String> {
        let mut v: Vec<String> = self.note.iter().cloned().collect();
        if let Status::Failed(e) = self.status_of(self.sel) {
            v.push(tr(e).into());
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
        let base = &cfg.profiles[cfg.base];
        let mut s = St {
            path, instance, sel: 0, draft: Profile::default(), page: 0, on: cfg.on(T::ShowOnLaunch),
            base: base.uid, rule: None, overruled: None, waiting: Vec::new(), forced: None, rot: base.uid, rot_next: 0, active: None, away: false,
            shown_ms: now, started_ms: now, connected_ms: now, sessions: 0, status: Status::Off, note: None,
            cpu_prev: sys::cpu_times(), cpu_at: now, cpu: 0, next_uid: cfg.profiles.len() as u32 + 1,
            hold: false, names: Vec::new(), pins: Default::default(), cfg,
        };
        if s.cfg.profiles[s.cfg.base].rotate {
            s.rot_next = now + s.rotate_ms();
        }
        s.select(s.base);
        s
    }
    /// Takes in what the connection thread reports. True when a new session needs its first status.
    pub fn connection_changed(&mut self) -> bool {
        let now = sys::now_ms();
        let (status, mut note) = rpc::status(0);
        let n = rpc::sessions(0);
        let mut fresh = n != self.sessions && matches!(status, Status::Connected(_));
        if fresh {
            self.sessions = n;
            self.connected_ms = now;
        }
        self.status = status;
        for (i, p) in self.pins.iter_mut().enumerate() {
            let (n, complaint);
            (p.status, complaint) = rpc::status(i + 1);
            n = rpc::sessions(i + 1);
            if n != p.sessions && matches!(p.status, Status::Connected(_)) {
                (p.sessions, p.connected_ms, fresh) = (n, now, true);
            }
            note = note.or(complaint);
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
    pub fn show_row(&mut self, n: usize) {
        self.save();
        if let Some(u) = self.cfg.profiles.get(n).map(|p| p.uid) {
            self.on = true;
            self.note = None;
            self.show(u);
            self.save();
        }
    }
    pub fn toggle_member(&mut self, n: usize) {
        if let Some(p) = self.cfg.profiles.get_mut(n) {
            p.rotate = !p.rotate;
            if p.uid == self.sel {
                self.draft.rotate = p.rotate;
            }
        }
        self.save();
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
        let (gone, i) = (self.sel, self.index(self.sel));
        self.cfg.profiles.remove(i);
        let next = self.cfg.profiles[i.min(self.cfg.profiles.len() - 1)].uid;
        if self.base == gone {
            self.base = next;
        }
        self.select(next);
        self.save();
    }
    pub fn new_profile(&mut self) {
        self.save();
        let mut p = Config::default().profiles.remove(0);
        p.rotate = self.cfg.on(T::Rotation);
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
    pub fn save_and_show(&mut self) {
        self.note = None;
        self.save();
        self.on = true;
        self.show(self.sel);
    }
    /// Puts the changes made so far into effect.
    pub fn apply(&mut self) {
        self.note = None;
        self.save();
    }
    /// The next of the rotation if there is one, otherwise simply the next in the list.
    pub fn next_profile(&mut self) {
        let cur = self.active.unwrap_or(self.base);
        let n = live::next_in_rotation(&self.cfg, cur, None, &self.skipped()).unwrap_or_else(|| {
            let (i, len) = (self.index(cur), self.cfg.profiles.len());
            (1..=len).map(|k| &self.cfg.profiles[(i + k) % len]).find(|p| !p.pin).map_or(cur, |p| p.uid)
        });
        self.on = true;
        self.show(n);
        self.save();
    }
    /// Flips a setting; anything the system must do about it is up to the caller.
    pub fn flip(&mut self, t: T) {
        let v = !self.cfg.on(t);
        self.cfg.t[t as usize] = v;
        if t == T::Rotation {
            self.rot_next = 0;
            // Switching it on with nothing marked means "all of them".
            if v && !self.cfg.profiles.iter().any(|p| p.rotate) {
                self.cfg.profiles.iter_mut().for_each(|p| p.rotate = true);
                self.draft.rotate = true;
            }
        }
    }
    pub fn set_every(&mut self, secs: u64) {
        self.cfg.g[G::RotateSecs as usize] = secs.clamp(MIN_EVERY, 86_400).to_string();
        self.rot_next = sys::now_ms() + self.rotate_ms();
        self.save();
    }
}

impl St {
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

pub struct Row { pub title: String, pub sub: String, pub image: String, pub app: String, pub showing: bool, pub member: bool, pub pinned: bool, pub turn: bool, pub rotation: bool, pub last: bool }

impl St {
    /// Is the rotation what decides the current status?
    pub fn rotating(&self) -> bool {
        self.on && self.cfg.on(T::Rotation) && self.active == Some(self.rot) && (self.rule.is_none() || self.overruled.is_some())
            && self.cfg.profiles.iter().any(|p| p.rotate && !p.pin && p.uid != self.rot && !self.waiting.contains(&p.uid))
    }
    pub fn row(&self, n: usize) -> Option<Row> {
        let p = self.cfg.profiles.get(n)?;
        let p = if p.uid == self.sel { &self.draft } else { p };
        let chosen = self.chosen(p.uid);
        let showing = chosen && !self.away && matches!(self.status_of(p.uid), Status::Connected(_));
        let next = self.rotating() && !self.cfg.on(T::Shuffle) && live::next_in_rotation(&self.cfg, self.rot, None, &self.skipped()) == Some(p.uid);
        let rotation = self.cfg.on(T::Rotation) && !p.pin;
        let turn = self.active == Some(p.uid) && self.rotating();
        let sub = if showing && turn && !(self.hold && self.sel == p.uid) {
            trf("Live, {0} left", &[&clock(self.rot_next - sys::now_ms() + 999)])
        } else if showing && [F::Name, F::Details, F::State, F::LargeKey].iter().all(|&f| p.t(f).is_empty()) {
            tr("Not showing").into()
        } else if showing {
            tr(if p.pin { "Always live" } else { "Live" }).into()
        } else if chosen && St::app_id(p).is_empty() {
            tr("Not showing").into()
        } else if chosen {
            if self.away { tr("Hidden while you're away").into() } else { tr("Waiting for Discord").into() }
        } else if next {
            tr("Next").into()
        } else if !p.t(F::Programs).is_empty() {
            trf("With {0}", &[p.t(F::Programs)])
        } else if p.has_rules() {
            let days: Vec<&str> = p.t(F::Days).split(',').map(|d| tr(d.trim())).collect();
            format!("{} {}", days.join(" "), p.t(F::Hours)).trim().to_string()
        } else if p.pin {
            tr("Always shown").into()
        } else if rotation {
            tr(if p.rotate { "In the loop" } else { "Skipped" }).into()
        } else {
            tr("Click to show").into()
        };
        Some(Row { title: p.title().into(), sub, image: p.t(F::LargeKey).into(), app: St::app_id(p).into(), showing, member: p.rotate, pinned: p.pin, turn, rotation, last: n + 1 == self.cfg.profiles.len() })
    }
}

pub fn clock(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

