// Timer state machine, ported from TickTrayApp in main.py (v0.3.4).
use crate::config::{Config, NAME_MAX_CHARS};
use std::time::{Duration, Instant, SystemTime};

pub const QUICK_MINUTES: [i64; 4] = [5, 10, 25, 45];
const EXTEND_SECONDS: f64 = 300.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Running,
    Paused,
    Finished,
}

pub struct Timer {
    pub state: State,
    pub total_seconds: f64,
    pub name: String,
    deadline: Instant,
    paused_remaining: f64,
}

/// Wall-clock seconds since 1970, the unit of timerEndsAt.
pub fn wall_now() -> f64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

fn secs(s: f64) -> Duration {
    Duration::from_secs_f64(s.max(0.0))
}

impl Default for Timer {
    fn default() -> Self {
        Self { state: State::Idle, total_seconds: 0.0, name: String::new(), deadline: Instant::now(), paused_remaining: 0.0 }
    }
}

impl Timer {
    pub fn remaining(&self) -> f64 {
        match self.state {
            State::Running => self.deadline.saturating_duration_since(Instant::now()).as_secs_f64(),
            State::Paused => self.paused_remaining,
            _ => 0.0,
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self.state, State::Running | State::Paused)
    }

    pub fn start(&mut self, seconds: f64, name: &str) {
        self.name = name.trim().chars().take(NAME_MAX_CHARS).collect();
        self.total_seconds = seconds;
        self.deadline = Instant::now() + secs(seconds);
        self.state = State::Running;
    }

    pub fn start_minutes(&mut self, minutes: i64, name: &str) {
        self.start(minutes as f64 * 60.0, name);
    }

    pub fn start_default(&mut self, cfg: &Config) {
        self.start_minutes(cfg.default_minutes, "");
    }

    pub fn snooze(&mut self, cfg: &Config) {
        self.start_minutes(cfg.default_snooze_minutes, "");
    }

    pub fn toggle_pause(&mut self) {
        match self.state {
            State::Running => {
                self.paused_remaining = self.remaining();
                self.state = State::Paused;
            }
            State::Paused => {
                self.deadline = Instant::now() + secs(self.paused_remaining);
                self.state = State::Running;
            }
            _ => {}
        }
    }

    /// Single click on the tray icon (and Ctrl+Alt+T): pause/resume, or start the default timer.
    pub fn click(&mut self, cfg: &Config) {
        if self.is_active() { self.toggle_pause() } else { self.start_default(cfg) }
    }

    /// +5 minutes on a running/paused timer, or a fresh 5-minute one after it finished.
    /// Returns false when nothing changed.
    pub fn add_five_minutes(&mut self, cfg: &Config) -> bool {
        if self.state == State::Finished {
            self.start_minutes(5.min(cfg.maximum_minutes), "");
            return true;
        }
        if !self.is_active() {
            return false;
        }
        let extra = EXTEND_SECONDS.min(cfg.maximum_minutes as f64 * 60.0 - self.remaining());
        if extra <= 0.0 {
            return false;
        }
        self.total_seconds += extra;
        match self.state {
            State::Running => self.deadline += secs(extra),
            _ => self.paused_remaining += extra,
        }
        true
    }

    pub fn stop(&mut self) {
        self.state = State::Idle;
    }

    /// Call on every tick; returns true once, when the timer just ran out.
    pub fn tick(&mut self) -> bool {
        if self.state == State::Running && self.remaining() <= 0.0 {
            self.state = State::Finished;
            return true;
        }
        false
    }

    /// After sleep/hibernate: rebase the monotonic deadline on the stored wall-clock end.
    pub fn resync(&mut self, ends_at: Option<f64>) {
        if let (State::Running, Some(end)) = (self.state, ends_at) {
            self.deadline = Instant::now() + secs(end - wall_now());
        }
    }

    /// Store the timer in the config (wall clock) so it survives a restart.
    pub fn remember(&self, cfg: &mut Config) {
        let active = self.is_active();
        cfg.timer_ends_at = (self.state == State::Running).then(|| wall_now() + self.remaining());
        cfg.timer_paused_remaining = (self.state == State::Paused).then(|| self.remaining());
        cfg.timer_total = active.then(|| (self.total_seconds as i64).max(1));
        cfg.timer_name = if active { self.name.clone() } else { String::new() };
    }

    /// Pick the timer back up from the config; ended while closed means Finished, silently.
    pub fn restore(cfg: &Config) -> Self {
        let mut t = Self::default();
        let Some(total) = cfg.timer_total else { return t };
        t.total_seconds = total as f64;
        t.name = cfg.timer_name.clone();
        if let Some(paused) = cfg.timer_paused_remaining {
            t.paused_remaining = paused.min(total as f64);
            t.state = State::Paused;
        } else if let Some(end) = cfg.timer_ends_at {
            let left = end - wall_now();
            if left > 0.0 {
                t.deadline = Instant::now() + secs(left);
                t.state = State::Running;
            } else {
                t.state = State::Finished;
            }
        }
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn cfg() -> Config {
        let mut c = crate::config::validate(&Value::Null);
        c.default_minutes = 20;
        c.default_snooze_minutes = 5;
        c
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1.0
    }

    #[test]
    fn click_starts_then_pauses_then_resumes() {
        let c = cfg();
        let mut t = Timer::default();
        t.click(&c);
        assert_eq!(t.state, State::Running);
        assert!(near(t.remaining(), 1200.0));
        t.click(&c);
        assert_eq!(t.state, State::Paused);
        assert!(near(t.remaining(), 1200.0));
        t.click(&c);
        assert_eq!(t.state, State::Running);
    }

    #[test]
    fn add_five_respects_maximum_and_restarts_after_finish() {
        let mut c = cfg();
        c.maximum_minutes = 22;
        let mut t = Timer::default();
        assert!(!t.add_five_minutes(&c)); // idle: nothing
        t.start_minutes(20, "");
        assert!(t.add_five_minutes(&c));
        assert!(near(t.remaining(), 22.0 * 60.0)); // capped at the maximum
        t.add_five_minutes(&c); // at most the time that passed meanwhile, as in v0.3.4
        assert!(t.remaining() <= 22.0 * 60.0);
        t.toggle_pause();
        assert!(t.add_five_minutes(&c) || near(t.remaining(), 22.0 * 60.0));
        assert!(t.remaining() <= 22.0 * 60.0);
        t.state = State::Finished;
        assert!(t.add_five_minutes(&c));
        assert_eq!(t.state, State::Running);
        assert!(near(t.remaining(), 300.0));
    }

    #[test]
    fn finishes_once() {
        let mut t = Timer::default();
        t.start(0.0, "");
        assert!(t.tick());
        assert_eq!(t.state, State::Finished);
        assert!(!t.tick());
    }

    #[test]
    fn name_is_trimmed_and_capped() {
        let mut t = Timer::default();
        t.start(60.0, &format!("  {}  ", "ب".repeat(45)));
        assert_eq!(t.name.chars().count(), NAME_MAX_CHARS);
    }

    #[test]
    fn remember_and_restore_round_trip() {
        let mut c = cfg();
        let mut t = Timer::default();
        t.start(600.0, "tea");
        t.remember(&mut c);
        let r = Timer::restore(&c);
        assert_eq!((r.state, r.name.as_str()), (State::Running, "tea"));
        assert!(near(r.remaining(), 600.0));

        t.toggle_pause();
        let paused_left = t.remaining();
        t.remember(&mut c);
        assert_eq!(c.timer_ends_at, None);
        let restored = Timer::restore(&c);
        assert_eq!(restored.state, State::Paused);
        assert!(near(restored.remaining(), paused_left));

        c.timer_paused_remaining = None;
        c.timer_ends_at = Some(wall_now() - 5.0);
        assert_eq!(Timer::restore(&c).state, State::Finished);

        t.stop();
        t.remember(&mut c);
        assert_eq!((c.timer_total, c.timer_name.as_str()), (None, ""));
        assert_eq!(Timer::restore(&c).state, State::Idle);
    }

    #[test]
    fn resync_uses_the_wall_clock_end() {
        let mut t = Timer::default();
        t.start(10.0, "");
        t.resync(Some(wall_now() + 500.0));
        assert!(near(t.remaining(), 500.0));
    }
}
