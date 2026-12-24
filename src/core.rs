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
    pub finished_at: Option<f64>,
}

/// Captured state of an active timer so a silent replacement can be undone.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub state: State,
    pub total_seconds: f64,
    pub name: String,
    pub remaining_at_capture: f64,
    pub captured_at: Instant,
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
        Self {
            state: State::Idle,
            total_seconds: 0.0,
            name: String::new(),
            deadline: Instant::now(),
            paused_remaining: 0.0,
            finished_at: None,
        }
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

    pub fn snapshot(&self) -> Option<Snapshot> {
        if !self.is_active() {
            return None;
        }
        Some(Snapshot {
            state: self.state,
            total_seconds: self.total_seconds,
            name: self.name.clone(),
            remaining_at_capture: self.remaining(),
            captured_at: Instant::now(),
        })
    }

    /// Restores a previously captured active timer, accounting for elapsed time if it was running.
    /// Returns true if the restored timer had already run out while waiting for undo.
    pub fn restore_snapshot(&mut self, snap: Snapshot) -> bool {
        self.total_seconds = snap.total_seconds;
        self.name = snap.name;
        match snap.state {
            State::Paused => {
                self.paused_remaining = snap.remaining_at_capture.max(0.0);
                self.state = State::Paused;
                self.finished_at = None;
                false
            }
            State::Running => {
                let left = snap.remaining_at_capture - snap.captured_at.elapsed().as_secs_f64();
                if left > 0.0 {
                    self.deadline = Instant::now() + secs(left);
                    self.state = State::Running;
                    self.finished_at = None;
                    false
                } else {
                    self.state = State::Finished;
                    self.finished_at = Some(wall_now());
                    true
                }
            }
            _ => {
                self.state = State::Idle;
                self.finished_at = None;
                false
            }
        }
    }

    pub fn start(&mut self, seconds: f64, name: &str) {
        self.name = name.trim().chars().take(NAME_MAX_CHARS).collect();
        self.total_seconds = seconds;
        self.deadline = Instant::now() + secs(seconds);
        self.state = State::Running;
        self.finished_at = None;
    }

    pub fn start_minutes(&mut self, minutes: i64, name: &str) {
        self.start(minutes as f64 * 60.0, name);
    }

    pub fn start_default(&mut self, cfg: &Config) {
        self.start_minutes(cfg.default_minutes, "");
    }

    pub fn snooze(&mut self, cfg: &Config) {
        let name = self.name.clone();
        self.start_minutes(cfg.default_snooze_minutes, &name);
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

    /// Single click on the tray icon (and Ctrl+Alt+T): pause/resume, dismiss Finished, or start default.
    pub fn click(&mut self, cfg: &Config) {
        match self.state {
            State::Running | State::Paused => self.toggle_pause(),
            State::Finished => self.stop(),
            State::Idle => self.start_default(cfg),
        }
    }

    /// +5 minutes on a running/paused timer, or a fresh 5-minute one after it finished (keeping the name).
    /// Returns false when nothing changed.
    pub fn add_five_minutes(&mut self, cfg: &Config) -> bool {
        if self.state == State::Finished {
            let name = self.name.clone();
            self.start_minutes(5.min(cfg.maximum_minutes), &name);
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
        self.name.clear();
        self.finished_at = None;
    }

    /// Call on every tick; returns true once, when the timer just ran out.
    pub fn tick(&mut self) -> bool {
        if self.state == State::Running && self.remaining() <= 0.0 {
            self.state = State::Finished;
            self.finished_at = Some(wall_now());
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

    /// Store the timer in the config (wall clock) so it survives a restart, including Finished name/time.
    pub fn remember(&self, cfg: &mut Config) {
        match self.state {
            State::Running => {
                cfg.timer_ends_at = Some(wall_now() + self.remaining());
                cfg.timer_paused_remaining = None;
                cfg.timer_total = Some((self.total_seconds as i64).max(1));
                cfg.timer_name = self.name.clone();
            }
            State::Paused => {
                cfg.timer_ends_at = None;
                cfg.timer_paused_remaining = Some(self.remaining());
                cfg.timer_total = Some((self.total_seconds as i64).max(1));
                cfg.timer_name = self.name.clone();
            }
            State::Finished => {
                cfg.timer_ends_at = self.finished_at.or_else(|| Some(wall_now()));
                cfg.timer_paused_remaining = None;
                cfg.timer_total = Some((self.total_seconds as i64).max(1));
                cfg.timer_name = self.name.clone();
            }
            State::Idle => {
                cfg.timer_ends_at = None;
                cfg.timer_paused_remaining = None;
                cfg.timer_total = None;
                cfg.timer_name = String::new();
            }
        }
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
                t.finished_at = Some(end);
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

    #[test]
    fn click_when_finished_dismisses_first_then_starts() {
        let c = cfg();
        let mut t = Timer::default();
        t.start(0.0, "tea");
        assert!(t.tick());
        assert_eq!(t.state, State::Finished);
        // First click dismisses Finished -> Idle instead of starting a new timer.
        t.click(&c);
        assert_eq!(t.state, State::Idle);
        assert_eq!(t.name, "");
        // Second click starts the default timer.
        t.click(&c);
        assert_eq!(t.state, State::Running);
        assert!(near(t.remaining(), 1200.0));
    }

    #[test]
    fn snooze_extend_and_restart_preserve_name() {
        let mut c = cfg();
        let mut t = Timer::default();
        t.start(60.0, "الشاي");
        t.state = State::Finished;
        t.finished_at = Some(wall_now() - 10.0);
        // Persists across restart while Finished.
        t.remember(&mut c);
        assert_eq!(c.timer_name, "الشاي");
        assert!(c.timer_total.is_some());
        assert!(c.timer_ends_at.is_some());
        let mut restored = Timer::restore(&c);
        assert_eq!(restored.state, State::Finished);
        assert_eq!(restored.name, "الشاي");
        assert!(restored.finished_at.is_some());

        // Snooze keeps the name.
        restored.snooze(&c);
        assert_eq!(restored.state, State::Running);
        assert_eq!(restored.name, "الشاي");

        // +5 min after finish also keeps the name.
        restored.state = State::Finished;
        assert!(restored.add_five_minutes(&c));
        assert_eq!(restored.name, "الشاي");
    }

    #[test]
    fn undo_snapshot_restores_running_and_paused_with_elapsed() {
        let mut t = Timer::default();
        t.start(300.0, "coffee");
        t.toggle_pause();
        let snap_paused = t.snapshot().unwrap();
        t.start(60.0, "other");
        assert!(!t.restore_snapshot(snap_paused));
        assert_eq!(t.state, State::Paused);
        assert_eq!(t.name, "coffee");
        assert!(near(t.remaining(), 300.0));

        // Running snapshot accounts for elapsed time.
        let snap_running = Snapshot {
            state: State::Running,
            total_seconds: 600.0,
            name: "run".into(),
            remaining_at_capture: 100.0,
            captured_at: Instant::now() - Duration::from_secs(10),
        };
        assert!(!t.restore_snapshot(snap_running));
        assert_eq!(t.state, State::Running);
        assert_eq!(t.name, "run");
        assert!(near(t.remaining(), 90.0));

        // Running snapshot that already expired during undo window finishes immediately.
        let snap_expired = Snapshot {
            state: State::Running,
            total_seconds: 60.0,
            name: "done".into(),
            remaining_at_capture: 2.0,
            captured_at: Instant::now() - Duration::from_secs(5),
        };
        assert!(t.restore_snapshot(snap_expired));
        assert_eq!(t.state, State::Finished);
        assert_eq!(t.name, "done");
    }
}
