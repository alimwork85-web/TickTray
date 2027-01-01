// Settings in %APPDATA%\TickTray\config.json, same keys and rules as config.py (v0.3.4).
use serde_json::{Map, Value, json};
use std::{fs, io, path::{Path, PathBuf}};
use windows::{
    Win32::{Globalization::GetUserDefaultUILanguage, System::Registry::*},
    core::{HSTRING, w},
};

pub const APP_NAME: &str = "TickTray";
pub const HARD_MAX_MINUTES: i64 = 10080;
pub const NAME_MAX_CHARS: usize = 40;
pub const RECENT_MAX: usize = 3;
const RUN_KEY: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentTimer {
    pub minutes: i64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub default_minutes: i64,
    pub default_snooze_minutes: i64,
    pub maximum_minutes: i64,
    pub completion_sound: bool,
    pub start_with_windows: bool,
    pub last_custom_minutes: i64,
    pub language: String,
    pub timer_ends_at: Option<f64>,
    pub timer_paused_remaining: Option<f64>,
    pub timer_total: Option<i64>,
    pub timer_name: String,
    pub recent_timers: Vec<RecentTimer>,
    pub pomodoro_phase: Option<String>,
    pub pomodoro_cycle: Option<u8>,
    pub pomodoro_total: Option<u8>,
}

pub fn app_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join(APP_NAME)
}

pub fn config_file() -> PathBuf {
    app_dir().join("config.json")
}

/// Arabic when the Windows UI language is Arabic, English otherwise.
pub fn system_language() -> String {
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    if lang_id & 0x3FF == 0x01 { "ar" } else { "en" }.into()
}

/// A JSON number that is not a bool (serde_json keeps bools apart already).
fn number(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64)
}

fn as_int(v: Option<&Value>, default: i64, low: i64, high: i64) -> i64 {
    // int() in Python truncates toward zero; `as` does the same and saturates.
    number(v).map_or(default, |n| (n as i64).clamp(low, high))
}

/// A positive number (wall-clock seconds) or None.
fn as_positive(v: Option<&Value>) -> Option<f64> {
    number(v).filter(|n| *n > 0.0 && n.is_finite())
}

/// Python truthiness, as config.py uses bool(value).
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

pub fn validate(raw: &Value) -> Config {
    let empty = Map::new();
    let m = raw.as_object().unwrap_or(&empty);
    let maximum_minutes = as_int(m.get("maximumMinutes"), 1440, 1, HARD_MAX_MINUTES);
    let minutes = |key, default: i64| as_int(m.get(key), default.min(maximum_minutes), 1, maximum_minutes);
    let language = match m.get("language").and_then(Value::as_str) {
        Some(l @ ("ar" | "en")) => l.to_string(),
        _ => system_language(),
    };
    let mut recent_timers = Vec::new();
    if let Some(arr) = m.get("recentTimers").and_then(Value::as_array) {
        for entry in arr {
            if recent_timers.len() >= RECENT_MAX {
                break;
            }
            let Some(obj) = entry.as_object() else { continue };
            let Some(raw_min) = as_positive(obj.get("minutes")) else { continue };
            let minutes = (raw_min as i64).clamp(1, maximum_minutes);
            let name: String = obj
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .chars()
                .take(NAME_MAX_CHARS)
                .collect();
            let item = RecentTimer { minutes, name };
            if !recent_timers.contains(&item) {
                recent_timers.push(item);
            }
        }
    }
    let (pomodoro_phase, pomodoro_cycle, pomodoro_total) = match m.get("pomodoroPhase").and_then(Value::as_str) {
        Some(p @ ("work" | "short_break" | "long_break")) => {
            let total = as_int(m.get("pomodoroTotal"), 4, 1, 12) as u8;
            let cycle = as_int(m.get("pomodoroCycle"), 1, 1, total as i64) as u8;
            (Some(p.to_string()), Some(cycle), Some(total))
        }
        _ => (None, None, None),
    };
    Config {
        default_minutes: minutes("defaultMinutes", 20),
        default_snooze_minutes: minutes("defaultSnoozeMinutes", 5),
        maximum_minutes,
        completion_sound: m.get("completionSound").map_or(true, truthy),
        start_with_windows: m.get("startWithWindows").is_some_and(truthy),
        last_custom_minutes: minutes("lastCustomMinutes", 20),
        language,
        timer_ends_at: as_positive(m.get("timerEndsAt")),
        timer_paused_remaining: as_positive(m.get("timerPausedRemaining")),
        timer_total: as_positive(m.get("timerTotal")).map(|t| t as i64).filter(|t| *t > 0),
        timer_name: m
            .get("timerName")
            .and_then(Value::as_str)
            .unwrap_or("")
            .chars()
            .take(NAME_MAX_CHARS)
            .collect(),
        recent_timers,
        pomodoro_phase,
        pomodoro_cycle,
        pomodoro_total,
    }
}

impl Config {
    /// Records a started timer in the MRU list (up to 3 distinct `(minutes, name)` entries).
    pub fn record_recent(&mut self, seconds: f64, name: &str) {
        let minutes = ((seconds / 60.0).round() as i64).clamp(1, self.maximum_minutes);
        let name: String = name.trim().chars().take(NAME_MAX_CHARS).collect();
        let entry = RecentTimer { minutes, name };
        self.recent_timers.retain(|r| r != &entry);
        self.recent_timers.insert(0, entry);
        self.recent_timers.truncate(RECENT_MAX);
    }

    pub fn to_json(&self) -> Value {
        let recent: Vec<Value> = self
            .recent_timers
            .iter()
            .map(|r| json!({ "minutes": r.minutes, "name": r.name }))
            .collect();
        json!({
            "defaultMinutes": self.default_minutes,
            "defaultSnoozeMinutes": self.default_snooze_minutes,
            "maximumMinutes": self.maximum_minutes,
            "completionSound": self.completion_sound,
            "startWithWindows": self.start_with_windows,
            "lastCustomMinutes": self.last_custom_minutes,
            "language": self.language,
            "timerEndsAt": self.timer_ends_at,
            "timerPausedRemaining": self.timer_paused_remaining,
            "timerTotal": self.timer_total,
            "timerName": self.timer_name,
            "recentTimers": recent,
            "pomodoroPhase": self.pomodoro_phase,
            "pomodoroCycle": self.pomodoro_cycle,
            "pomodoroTotal": self.pomodoro_total,
        })
    }
}

/// Result of loading config.json: `save_blocked` is true when reading failed due to an I/O error
/// (e.g. locked file) or a corrupt file could not be moved aside, so startup must not overwrite it.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadResult {
    pub config: Config,
    pub save_blocked: bool,
}

/// Moves a corrupt config file to a sibling name that never clobbers an earlier backup.
fn move_corrupt_aside(path: &Path) -> io::Result<PathBuf> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut n = 1u32;
    loop {
        let name = if n == 1 {
            "config.corrupt.json".to_string()
        } else {
            format!("config.corrupt.{n}.json")
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            fs::rename(path, &candidate)?;
            return Ok(candidate);
        }
        n = n.saturating_add(1);
    }
}

/// Unreadable or broken config.json falls back to defaults, like load_config().
#[allow(dead_code)]
pub fn load() -> Config {
    load_checked().config
}

pub fn load_checked() -> LoadResult {
    load_from_checked(&config_file())
}

#[allow(dead_code)]
pub fn load_from(path: &PathBuf) -> Config {
    load_from_checked(path).config
}

pub fn load_from_checked(path: &PathBuf) -> LoadResult {
    match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Value>(text.trim_start_matches('\u{FEFF}')) {
            Ok(v) => LoadResult { config: validate(&v), save_blocked: false },
            Err(e) => {
                match move_corrupt_aside(path) {
                    Ok(backup) => {
                        crate::log::error(&format!(
                            "config.json corrupt ({e}); moved to {} and using defaults",
                            backup.file_name().and_then(|n| n.to_str()).unwrap_or("config.corrupt.json")
                        ));
                        LoadResult { config: validate(&Value::Null), save_blocked: false }
                    }
                    Err(me) => {
                        crate::log::error(&format!(
                            "config.json corrupt ({e}) and could not be backed up ({me}); using defaults without overwriting"
                        ));
                        LoadResult { config: validate(&Value::Null), save_blocked: true }
                    }
                }
            }
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => LoadResult { config: validate(&Value::Null), save_blocked: false },
        Err(e) => {
            crate::log::error(&format!("config.json unreadable ({e}); using defaults without overwriting"));
            LoadResult { config: validate(&Value::Null), save_blocked: true }
        }
    }
}

pub fn save(cfg: &Config) -> io::Result<()> {
    save_to(cfg, &config_file())
}

/// Atomic write: config.json.tmp first, then replace.
pub fn save_to(cfg: &Config, path: &PathBuf) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let checked = validate(&cfg.to_json());
    let text = serde_json::to_string_pretty(&checked.to_json()).map_err(io::Error::other)?;
    let mut tmp = path.clone().into_os_string();
    tmp.push(".tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

// ---- start with Windows (HKCU\...\Run) ----------------------------------------------------------------

fn autostart_command_for(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

fn autostart_command() -> io::Result<String> {
    Ok(autostart_command_for(&std::env::current_exe()?))
}

fn autostart_value_matches(stored: &str, expected: &str) -> bool {
    stored.trim().to_lowercase() == expected.trim().to_lowercase()
}

fn read_autostart_value() -> Option<String> {
    if cfg!(debug_assertions) {
        return None;
    }
    let name = HSTRING::from(APP_NAME);
    unsafe {
        let mut bytes = 0u32;
        if RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, &name, RRF_RT_REG_SZ, None, None, Some(&mut bytes)).is_err() || bytes < 2 {
            return None;
        }
        let mut buf = vec![0u16; (bytes as usize + 1) / 2];
        if RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, &name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut bytes)).is_err() {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

pub fn set_autostart(enabled: bool) -> io::Result<()> {
    if cfg!(debug_assertions) {
        crate::log::info(&format!("debug build: skipping HKCU Run write (enabled={enabled})"));
        return Ok(());
    }
    let name = HSTRING::from(APP_NAME);
    let result = unsafe {
        if enabled {
            let mut data: Vec<u16> = autostart_command()?.encode_utf16().collect();
            data.push(0);
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                &name,
                REG_SZ.0,
                Some(data.as_ptr().cast()),
                (data.len() * 2) as u32,
            )
        } else {
            match RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, &name) {
                e if e == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND => {
                    windows::Win32::Foundation::ERROR_SUCCESS
                }
                e => e,
            }
        }
    };
    result.ok().map_err(io::Error::other)
}

pub fn get_autostart() -> bool {
    read_autostart_value().is_some()
}

/// Checks autostart on startup: if already enabled with a stale path, updates it to the current EXE.
/// Never enables autostart for users who have not enabled it.
pub fn sync_autostart() -> bool {
    let Some(stored) = read_autostart_value() else {
        return false;
    };
    if let Ok(expected) = autostart_command()
        && !autostart_value_matches(&stored, &expected)
    {
        crate::log::info("updating autostart registry path to current executable");
        if let Err(e) = set_autostart(true) {
            crate::log::error(&format!("failed to update autostart path: {e}"));
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Scratch space inside target/, never the user's real %APPDATA%.
    fn test_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target").join("test-tmp")
    }

    #[test]
    fn defaults_when_missing_or_not_an_object() {
        for raw in [Value::Null, json!([1, 2]), json!("x")] {
            let c = validate(&raw);
            assert_eq!(c.default_minutes, 20);
            assert_eq!(c.default_snooze_minutes, 5);
            assert_eq!(c.maximum_minutes, 1440);
            assert!(c.completion_sound);
            assert!(!c.start_with_windows);
            assert_eq!(c.timer_ends_at, None);
            assert_eq!(c.timer_total, None);
            assert_eq!(c.timer_name, "");
        }
    }

    #[test]
    fn clamps_like_config_py() {
        let c = validate(&json!({
            "maximumMinutes": 99999, "defaultMinutes": 0, "defaultSnoozeMinutes": 7.9,
            "lastCustomMinutes": true, "completionSound": 0, "startWithWindows": "yes",
            "language": "fr", "timerTotal": 0.5, "timerEndsAt": -3, "timerPausedRemaining": false,
            "timerName": "x".repeat(50), "unknownKey": 1
        }));
        assert_eq!(c.maximum_minutes, HARD_MAX_MINUTES);
        assert_eq!(c.default_minutes, 1);
        assert_eq!(c.default_snooze_minutes, 7);
        assert_eq!(c.last_custom_minutes, 20); // bool is not a number
        assert!(!c.completion_sound);
        assert!(c.start_with_windows);
        assert!(c.language == "ar" || c.language == "en");
        assert_eq!(c.timer_total, None);
        assert_eq!(c.timer_ends_at, None);
        assert_eq!(c.timer_paused_remaining, None);
        assert_eq!(c.timer_name.chars().count(), 40);
        assert!(c.to_json().get("unknownKey").is_none());
    }

    #[test]
    fn defaults_shrink_to_a_small_maximum() {
        let c = validate(&json!({"maximumMinutes": 3}));
        assert_eq!((c.default_minutes, c.default_snooze_minutes, c.last_custom_minutes), (3, 3, 3));
    }

    #[test]
    fn reads_a_v034_file_and_round_trips() {
        // As written by the Python version (json.dump, indent=2, ensure_ascii=False).
        let py = r#"{
  "defaultMinutes": 25,
  "defaultSnoozeMinutes": 5,
  "maximumMinutes": 1440,
  "completionSound": true,
  "startWithWindows": false,
  "lastCustomMinutes": 40,
  "language": "ar",
  "timerEndsAt": 1765400123.456789,
  "timerPausedRemaining": null,
  "timerTotal": 1500,
  "timerName": "الشاي"
}"#;
        let dir = test_dir().join(format!("ticktray-test-{}", std::process::id()));
        let path = dir.join("config.json");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, py).unwrap();
        let c = load_from(&path);
        assert_eq!(c.default_minutes, 25);
        assert_eq!(c.timer_ends_at, Some(1765400123.456789));
        assert_eq!(c.timer_total, Some(1500));
        assert_eq!(c.timer_name, "الشاي");
        save_to(&c, &path).unwrap();
        assert!(!dir.join("config.json.tmp").exists());
        assert_eq!(load_from(&path), c);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn v034_integer_timer_end_unknown_key_and_language() {
        // json.dump leaves a whole-number timerEndsAt as an int, and config.py's _as_positive keeps it.
        let raw = json!({
            "defaultMinutes": 25,
            "defaultSnoozeMinutes": 5,
            "maximumMinutes": 1440,
            "completionSound": true,
            "startWithWindows": false,
            "lastCustomMinutes": 40,
            "language": "fr",
            "timerEndsAt": 1765400123,
            "timerPausedRemaining": null,
            "timerTotal": 1500,
            "timerName": "الشاي",
            "someFutureSetting": {"enabled": true}
        });
        let c = validate(&raw);
        assert_eq!(c.default_minutes, 25);
        assert_eq!(c.timer_ends_at, Some(1765400123.0));
        assert_eq!(c.timer_total, Some(1500));
        assert_eq!(c.timer_name, "الشاي");
        // An unknown language falls back to the Windows UI language, like config.py.
        assert!(c.language == "ar" || c.language == "en");
        // The unknown key is ignored and does not survive a save (`update` keeps known keys only).
        assert!(c.to_json().get("someFutureSetting").is_none());
        assert_eq!(validate(&c.to_json()), c);
    }

    #[test]
    fn broken_file_gives_defaults() {
        let dir = test_dir().join(format!("ticktray-broken-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.json");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, "{not json").unwrap();
        let res = load_from_checked(&path);
        assert_eq!(res.config.default_minutes, 20);
        assert!(!res.save_blocked);
        assert!(!path.exists(), "corrupt file should be moved aside");
        assert_eq!(fs::read_to_string(dir.join("config.corrupt.json")).unwrap(), "{not json");

        // A second corrupt file must not clobber the first backup.
        fs::write(&path, "{also broken").unwrap();
        let res2 = load_from_checked(&path);
        assert!(!res2.save_blocked);
        assert_eq!(fs::read_to_string(dir.join("config.corrupt.json")).unwrap(), "{not json");
        assert_eq!(fs::read_to_string(dir.join("config.corrupt.2.json")).unwrap(), "{also broken");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn locked_or_unreadable_file_blocks_overwrite() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = test_dir().join(format!("ticktray-locked-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.json");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, r#"{"defaultMinutes": 42}"#).unwrap();
        // Hold an exclusive lock (share_mode 0) so read_to_string fails with an I/O error.
        let _lock = fs::OpenOptions::new().read(true).write(true).share_mode(0).open(&path).unwrap();
        let res = load_from_checked(&path);
        assert_eq!(res.config.default_minutes, 20);
        assert!(res.save_blocked, "read error must block automatic overwrite");
        assert!(path.exists());
        assert!(!dir.join("config.corrupt.json").exists());
        drop(_lock);
        assert_eq!(fs::read_to_string(&path).unwrap(), r#"{"defaultMinutes": 42}"#);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn autostart_path_matching() {
        let expected = autostart_command_for(Path::new(r"C:\Users\Ali\AppData\Local\Programs\TickTray\TickTray.exe"));
        assert!(autostart_value_matches(&expected, &expected));
        assert!(autostart_value_matches(
            r#""c:\users\ali\appdata\local\programs\ticktray\ticktray.exe""#,
            &expected,
        ));
        assert!(!autostart_value_matches(r#""C:\Old\TickTray.exe""#, &expected));
        assert!(!autostart_value_matches(r#"C:\Users\Ali\AppData\Local\Programs\TickTray\TickTray.exe"#, &expected));
    }

    #[test]
    fn recent_timers_validate_dedup_and_cap() {
        let raw = json!({
            "maximumMinutes": 60,
            "recentTimers": [
                {"minutes": 25, "name": "  الشاي  "},
                {"minutes": 0, "name": "invalid zero"},
                {"minutes": true, "name": "invalid bool"},
                {"minutes": 25, "name": "الشاي"},
                {"minutes": 999, "name": "clamped"},
                {"minutes": 10, "name": ""},
                {"minutes": 5, "name": "fourth dropped"}
            ]
        });
        let mut c = validate(&raw);
        assert_eq!(
            c.recent_timers,
            vec![
                RecentTimer { minutes: 25, name: "الشاي".into() },
                RecentTimer { minutes: 60, name: "clamped".into() },
                RecentTimer { minutes: 10, name: String::new() },
            ]
        );
        // Re-recording an existing item moves it to the top without duplicating.
        c.record_recent(600.0, "");
        assert_eq!(c.recent_timers[0], RecentTimer { minutes: 10, name: String::new() });
        assert_eq!(c.recent_timers.len(), 3);
        // Round-trips cleanly through JSON and validate.
        assert_eq!(validate(&c.to_json()).recent_timers, c.recent_timers);
    }

    #[test]
    fn pomodoro_fields_validate_and_round_trip() {
        let valid = validate(&json!({
            "pomodoroPhase": "short_break",
            "pomodoroCycle": 2,
            "pomodoroTotal": 4
        }));
        assert_eq!(valid.pomodoro_phase.as_deref(), Some("short_break"));
        assert_eq!(valid.pomodoro_cycle, Some(2));
        assert_eq!(valid.pomodoro_total, Some(4));
        assert_eq!(validate(&valid.to_json()), valid);

        // Cycle larger than total is clamped; unknown phase clears all Pomodoro fields.
        let clamped = validate(&json!({
            "pomodoroPhase": "work",
            "pomodoroCycle": 99,
            "pomodoroTotal": 4
        }));
        assert_eq!(clamped.pomodoro_cycle, Some(4));

        let invalid = validate(&json!({
            "pomodoroPhase": "bogus",
            "pomodoroCycle": 2,
            "pomodoroTotal": 4
        }));
        assert_eq!(invalid.pomodoro_phase, None);
        assert_eq!(invalid.pomodoro_cycle, None);
        assert_eq!(invalid.pomodoro_total, None);
    }
}
