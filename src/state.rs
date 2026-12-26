//! What the app knows and decides, shared by the Windows and Mac interfaces.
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
    /// Newest version the user has been notified about.
    pub told: String,
    /// Control index of the last text box used, for "Insert live text".
    pub last_edit: usize,
}

impl St {
    pub fn ctx(&self, uid: u32) -> Ctx {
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
    pub fn refresh_ms(&self) -> i64 {
        self.cfg.number(G::RefreshSecs, 30, 15, 86_400) as i64 * 1000
    }
    pub fn rotate_ms(&self) -> i64 {
        self.cfg.number(G::RotateSecs, 60, 15, 86_400) as i64 * 1000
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
    /// Copies the edited profile back and writes the settings file.
    pub fn save(&mut self) {
        let i = self.index(self.sel);
        self.cfg.profiles[i] = self.draft.clone();
        self.cfg.base = self.index(self.base);
        if let Err(e) = sys::save(&self.path, &write_config(&self.cfg)) {
            self.note = Some(format!("Couldn't save settings: {e}"));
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
        self.next_uid += 1;
        let uid = p.uid;
        self.cfg.profiles.insert((after + 1).min(self.cfg.profiles.len()), p);
        self.select(uid);
        true
    }
    /// Makes a profile the chosen one right now.
    pub fn show(&mut self, uid: u32) {
        self.base = uid;
        self.rot = uid;
        self.rot_next = sys::now_ms() + self.rotate_ms();
        self.active = None;
        self.overruled = self.rule;
    }
    pub fn app_id(p: &Profile) -> &str {
        let id = p.t(F::AppId);
        if (15..=22).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()) { id } else { "" }
    }

    /// Works out what should be shown, tells the connection thread, and returns when to look again.
    pub fn evaluate(&mut self) -> Option<i64> {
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

    pub fn status_line(&self) -> (String, Tone) {
        let (good, wait, bad, grey) = (Tone::Good, Tone::Wait, Tone::Bad, Tone::Off);
        let shown = self.active.and_then(|u| self.profile(u));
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

    /// Everything as it should be right after launch.
    pub fn new(path: PathBuf, instance: String, cfg: Config) -> St {
        let now = sys::now_ms();
        let base = &cfg.profiles[cfg.base];
        let mut s = St {
            path, instance, sel: 0, draft: Profile::default(), page: 0, on: cfg.on(T::ShowOnLaunch),
            base: base.uid, rule: None, overruled: None, rot: base.uid, rot_next: 0, active: None, away: false,
            shown_ms: now, started_ms: now, connected_ms: now, sessions: 0, status: Status::Off, note: None,
            cpu_prev: sys::cpu_times(), cpu_at: now, cpu: 0, next_uid: cfg.profiles.len() as u32 + 1,
            told: String::new(), last_edit: 0, cfg,
        };
        if s.cfg.profiles[s.cfg.base].rotate {
            s.rot_next = now + s.rotate_ms();
        }
        s.select(s.base);
        s
    }
    /// Takes in what the connection thread reports. True when a new session needs its first status.
    pub fn connection_changed(&mut self) -> bool {
        let (status, note) = rpc::status();
        let n = rpc::sessions();
        let fresh = n != self.sessions && matches!(status, Status::Connected(_));
        if fresh {
            self.sessions = n;
            self.connected_ms = sys::now_ms();
        }
        self.status = status;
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
        let mut p = self.draft.clone();
        p.set(F::Title, &format!("{} copy", self.draft.title()));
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
        p.set(F::Title, "New profile");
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
    /// The next of the rotation if there is one, otherwise simply the next in the list.
    pub fn next_profile(&mut self) {
        let cur = self.active.unwrap_or(self.base);
        let n = live::next_in_rotation(&self.cfg, cur, None).unwrap_or_else(|| {
            let i = (self.index(cur) + 1) % self.cfg.profiles.len();
            self.cfg.profiles[i].uid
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
        self.cfg.g[G::RotateSecs as usize] = secs.to_string();
        self.rot_next = sys::now_ms() + self.rotate_ms();
        self.save();
    }
}

pub struct Row { pub title: String, pub sub: String, pub showing: bool, pub member: bool, pub rotation: bool, pub last: bool }

impl St {
    /// Is the rotation what decides the current status?
    pub fn rotating(&self) -> bool {
        self.on && self.cfg.on(T::Rotation) && self.active == Some(self.rot) && (self.rule.is_none() || self.overruled.is_some())
            && self.cfg.profiles.iter().any(|p| p.rotate && p.uid != self.rot)
    }
    pub fn row(&self, n: usize) -> Option<Row> {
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

pub fn clock(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

