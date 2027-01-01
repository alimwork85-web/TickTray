// TickTray - system tray countdown timer (Rust rewrite)
#![windows_subsystem = "windows"]

mod card;
mod config;
mod core;
mod hover;
mod i18n;
mod icon;
mod log;
mod menu;
mod new_timer;
mod parse;
mod pill;
mod settings;
mod sound;
mod tray;

use crate::core::{QUICK_MINUTES, Snapshot, State, Timer, wall_now};
use config::Config;
use i18n::{minutes_text, t, tf};
use icon::Face;
use menu::Entry;
use std::{
    cell::{Cell, RefCell},
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
    time::{Duration, Instant},
};
use tray::Tray;
use windows::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{
            Input::KeyboardAndMouse::*,
            Shell::{NIN_BALLOONUSERCLICK, NIN_POPUPCLOSE, NIN_POPUPOPEN, NINF_KEY, NIN_SELECT},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

#[cfg(debug_assertions)]
const INSTANCE_MUTEX: windows::core::PCWSTR = w!(r"Local\TickTray.SingleInstance.Debug");
#[cfg(not(debug_assertions))]
const INSTANCE_MUTEX: windows::core::PCWSTR = w!(r"Local\TickTray.SingleInstance");

const HOTKEY_ID: i32 = 1;
const TICK_TIMER_ID: usize = 1;
const TICK_MS: u32 = 250;
const ALARM_TIMER_ID: usize = 2;
/// The chime stops by itself after a minute.
const ALARM_MS: u32 = 60_000;
/// Gentle icon pulse on completion for a limited duration (12 s), then steady.
const PULSE_TIMER_ID: usize = 3;
const PULSE_MS: u32 = 125;
const PULSE_SECS: u64 = 12;
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
/// Runs the work queued by `defer`.
const WM_DEFERRED: u32 = WM_APP + 2;

/// "TaskbarCreated": Explorer (re)started, so the tray icon must be added again.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static HOTKEY_TAKEN: AtomicBool = AtomicBool::new(false);

pub fn hotkey_taken() -> bool {
    HOTKEY_TAKEN.load(Ordering::Relaxed)
}

pub fn hover_snapshot() -> Option<hover::Snapshot> {
    with_app(|app| hover::Snapshot {
        state: app.timer.state,
        remaining: app.timer.remaining(),
        total: app.timer.total_seconds,
        name: app.timer.name.clone(),
        finished_at: app.timer.finished_at,
        default_minutes: app.config.default_minutes,
    })
}

struct App {
    hwnd: HWND,
    config: Config,
    config_save_blocked: bool,
    timer: Timer,
    undo: Option<Snapshot>,
    pulse_started: Option<Instant>,
    tray: Tray,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static HOST: Cell<Option<HWND>> = const { Cell::new(None) };
    static DEFERRED: RefCell<Vec<Box<dyn FnOnce()>>> = RefCell::new(Vec::new());
}

/// Runs `f` once the current message is done, outside any card's handler.
fn defer(f: impl FnOnce() + 'static) {
    DEFERRED.with_borrow_mut(|d| d.push(Box::new(f)));
    if let Some(host) = HOST.get() {
        let _ = unsafe { PostMessageW(Some(host), WM_DEFERRED, WPARAM(0), LPARAM(0)) };
    }
}

impl App {
    fn save_quietly(&self) {
        if self.config_save_blocked {
            return;
        }
        if let Err(e) = config::save(&self.config) {
            log::error(&format!("failed to save config: {e}"));
        }
    }

    /// Starts a new timer immediately; records in recents and shows a brief Undo banner if replacing.
    fn start_timer(&mut self, seconds: f64, name: &str) {
        let prev = self.timer.snapshot();
        self.config.record_recent(seconds, name);
        self.timer.start(seconds, name);
        self.after_change();
        if let Some(snap) = prev {
            let prev_name = snap.name.clone();
            let prev_rem = snap.remaining_at_capture;
            self.undo = Some(snap);
            defer(move || {
                if with_app(|a| a.undo.is_some()) == Some(true) {
                    pill::open_undo(&prev_name, prev_rem);
                }
            });
        }
    }

    fn start_minutes(&mut self, minutes: i64, name: &str) {
        self.start_timer(minutes as f64 * 60.0, name);
    }

    fn start_pomodoro(&mut self) {
        let prev = self.timer.snapshot();
        self.timer.start_pomodoro(&self.config);
        self.after_change();
        if let Some(snap) = prev {
            let prev_name = snap.name.clone();
            let prev_rem = snap.remaining_at_capture;
            self.undo = Some(snap);
            defer(move || {
                if with_app(|a| a.undo.is_some()) == Some(true) {
                    pill::open_undo(&prev_name, prev_rem);
                }
            });
        }
    }

    fn clear_undo(&mut self) {
        self.undo = None;
    }

    fn undo_replace(&mut self) {
        let Some(snap) = self.undo.take() else { return };
        let finished_now = self.timer.restore_snapshot(snap);
        self.after_change();
        if finished_now {
            self.announce(self.config.completion_sound);
        }
    }

    /// Persist the timer, run the 250 ms tick only while a timer is running, refresh the icon.
    fn after_change(&mut self) {
        self.undo = None;
        if self.timer.state != State::Finished {
            silence(self.hwnd);
            self.stop_pulse();
            pill::close();
        }
        self.timer.remember(&mut self.config);
        self.save_quietly();
        unsafe {
            if self.timer.state == State::Running {
                SetTimer(Some(self.hwnd), TICK_TIMER_ID, TICK_MS, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), TICK_TIMER_ID);
            }
        }
        self.refresh();
        defer(hover::refresh_if_open);
    }

    fn start_pulse(&mut self) {
        self.pulse_started = Some(Instant::now());
        unsafe { SetTimer(Some(self.hwnd), PULSE_TIMER_ID, PULSE_MS, None) };
    }

    fn stop_pulse(&mut self) {
        self.pulse_started = None;
        let _ = unsafe { KillTimer(Some(self.hwnd), PULSE_TIMER_ID) };
    }

    fn on_pulse(&mut self) {
        if self.timer.state != State::Finished {
            self.stop_pulse();
            return;
        }
        let expired = self.pulse_started.is_none_or(|s| s.elapsed() >= Duration::from_secs(PULSE_SECS));
        if expired {
            self.stop_pulse();
        }
        self.refresh();
    }

    /// Icon and tooltip for the current state.
    fn refresh(&mut self) {
        let (face, tip) = tray_visual(&self.timer, self.pulse_started);
        self.tray.set(face, &tip);
    }

    fn on_tick(&mut self) {
        if self.timer.tick() {
            self.after_change();
            self.announce(self.config.completion_sound);
        } else {
            self.refresh();
        }
    }

    /// Time's up: chime (if on), gentle limited icon pulse, Windows notification, and the pill.
    fn announce(&mut self, ring: bool) {
        if ring {
            sound::play();
            unsafe { SetTimer(Some(self.hwnd), ALARM_TIMER_ID, ALARM_MS, None) };
        }
        self.start_pulse();
        self.refresh();
        let name = self.timer.name.clone();
        let text = if name.is_empty() { t("notif").to_string() } else { tf("notif_named", &[("name", &name)]) };
        self.tray.notify(&text);
        let snooze = self.config.default_snooze_minutes;
        let finished_at = self.timer.finished_at.unwrap_or_else(wall_now);
        let next_pomo = self.timer.pomodoro.map(|p| p.next().minutes().min(self.config.maximum_minutes).max(1));
        defer(move || pill::open(&name, snooze, finished_at, next_pomo));
    }

    fn on_click(&mut self) {
        self.timer.click(&self.config);
        self.after_change();
    }

    fn on_resume(&mut self) {
        self.timer.resync(self.config.timer_ends_at);
        self.on_tick();
    }

    fn on_taskbar_created(&mut self) {
        self.tray.invalidate();
        self.tray.add();
        self.refresh();
    }

    fn on_dpi_change(&mut self) {
        hover::close();
        self.tray.invalidate();
        self.refresh();
    }

    fn menu_entries(&self) -> Vec<Entry> {
        build_menu_entries(&self.timer, &self.config)
    }

    fn on_command(&mut self, cmd: u32) {
        match cmd {
            menu::START_DEFAULT => {
                let m = self.config.default_minutes;
                self.start_minutes(m, "");
                return;
            }
            menu::POMODORO => {
                self.start_pomodoro();
                return;
            }
            menu::POMODORO_NEXT => {
                if !self.timer.advance_pomodoro(&self.config) {
                    return;
                }
            }
            menu::PAUSE_RESUME => self.timer.toggle_pause(),
            menu::EXTEND => {
                if !self.timer.add_five_minutes(&self.config) {
                    return;
                }
            }
            menu::SNOOZE => self.timer.snooze(&self.config),
            menu::CANCEL => self.timer.stop(),
            menu::QUIT => {
                let _ = unsafe { DestroyWindow(self.hwnd) };
                return;
            }
            c if (menu::QUICK..menu::QUICK + QUICK_MINUTES.len() as u32).contains(&c) => {
                self.start_minutes(QUICK_MINUTES[(c - menu::QUICK) as usize], "");
                return;
            }
            c if (menu::RECENT..menu::RECENT + config::RECENT_MAX as u32).contains(&c) => {
                let idx = (c - menu::RECENT) as usize;
                if let Some(rec) = self.config.recent_timers.get(idx).cloned() {
                    self.start_minutes(rec.minutes, &rec.name);
                }
                return;
            }
            _ => return,
        }
        self.after_change();
    }
}

/// Pure helper computing the tray icon face and tooltip text for the current timer state.
fn tray_visual(timer: &Timer, pulse_started: Option<Instant>) -> (Face, String) {
    match timer.state {
        State::Running => {
            let rem = timer.remaining();
            let total = timer.total_seconds;
            let fraction = if total > 0.0 { rem / total } else { 0.0 };
            // Whole degrees, so the icon is redrawn only when the arc visibly moves.
            let fraction = (fraction * 360.0).floor() / 360.0;
            let mut tip = format!("{}{}", i18n::LRM, icon::format_time(rem));
            if !timer.name.is_empty() {
                tip = format!("{} {tip}", timer.name);
            }
            let face = if rem > 0.0 && (rem.ceil() as i64) <= 59 {
                Face::LastMinute(fraction as f32, icon::last_minute_label(rem))
            } else {
                Face::Left(fraction as f32, icon::label(rem))
            };
            (face, tip)
        }
        State::Paused => {
            let rem = timer.remaining();
            let total = timer.total_seconds;
            let fraction = if total > 0.0 { rem / total } else { 0.0 };
            let fraction = (fraction * 360.0).floor() / 360.0;
            let time = format!("{}{}", i18n::LRM, icon::format_time(rem));
            let tip = if timer.name.is_empty() {
                tf("tip_paused", &[("time", &time)])
            } else {
                tf("tip_paused_named", &[("name", &timer.name), ("time", &time)])
            };
            (Face::Paused(fraction as f32), tip)
        }
        State::Finished => {
            let face = match pulse_started {
                Some(start) if start.elapsed() < Duration::from_secs(PULSE_SECS) => {
                    let t = start.elapsed().as_secs_f32();
                    let level = ((1.0 - (t * std::f32::consts::PI).cos()) * 0.5 * 8.0).round() as u8;
                    if level > 0 { Face::DonePulse(level) } else { Face::Done }
                }
                _ => Face::Done,
            };
            (face, t("tip_done").to_string())
        }
        State::Idle => (Face::Idle, t("tip_idle").to_string()),
    }
}

/// Pure helper building the tray menu entries for the given timer and config.
fn build_menu_entries(timer: &Timer, cfg: &Config) -> Vec<Entry> {
    let state = timer.state;
    let active = timer.is_active();
    let item = |id, text: String, glyph, enabled| Entry::Item { id, text, glyph, enabled };
    let mut entries = vec![
        item(menu::START_DEFAULT, tf("start_default", &[("mm", &minutes_text(cfg.default_minutes))]), '\u{E768}', true),
        Entry::Sub {
            text: t("quick").into(),
            glyph: '\u{E945}',
            items: QUICK_MINUTES
                .iter()
                .enumerate()
                .map(|(i, m)| item(menu::QUICK + i as u32, tf("quick_item", &[("mm", &minutes_text(*m))]), '\u{E916}', true))
                .collect(),
        },
        item(menu::POMODORO, t("pomodoro_menu").into(), '\u{E895}', true),
        item(menu::CUSTOM, t("custom").into(), '\u{E70F}', true),
        item(menu::UNTIL, t("until").into(), '\u{E823}', true),
    ];
    if !cfg.recent_timers.is_empty() {
        entries.push(Entry::Separator);
        for (i, rec) in cfg.recent_timers.iter().take(config::RECENT_MAX).enumerate() {
            let mm = minutes_text(rec.minutes);
            let label = if rec.name.is_empty() {
                mm
            } else {
                tf("recent_item", &[("name", &rec.name), ("mm", &mm)])
            };
            entries.push(item(menu::RECENT + i as u32, label, '\u{E81C}', true));
        }
    }
    entries.push(Entry::Separator);
    if let Some(pomo) = timer.pomodoro
        && state != State::Idle
    {
        let next = pomo.next();
        let next_mm = minutes_text(next.minutes().min(cfg.maximum_minutes).max(1));
        entries.push(item(
            menu::POMODORO_NEXT,
            tf("pomodoro_next", &[("phase", &next.label()), ("mm", &next_mm)]),
            '\u{E893}',
            true,
        ));
    }
    let paused = state == State::Paused;
    entries.push(item(
        menu::PAUSE_RESUME,
        t(if paused { "resume" } else { "pause" }).into(),
        if paused { '\u{E768}' } else { '\u{E769}' },
        active,
    ));
    entries.push(item(menu::EXTEND, t("extend5").into(), '\u{E710}', state != State::Idle));
    if state == State::Finished {
        let mm = minutes_text(cfg.default_snooze_minutes);
        entries.push(item(menu::SNOOZE, tf("snooze", &[("mm", &mm)]), '\u{E708}', true));
    }
    entries.push(item(menu::CANCEL, t("cancel_timer").into(), '\u{E711}', state != State::Idle));
    entries.push(Entry::Separator);
    entries.push(item(menu::SETTINGS, t("settings_menu").into(), '\u{E713}', true));
    entries.push(item(menu::QUIT, t("quit").into(), '\u{E7E8}', true));
    entries
}

/// Runs `f` on the app, unless it is already borrowed (a nested message loop): then skips.
fn with_app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

fn show_menu(hwnd: HWND, at: POINT) {
    // The menu runs its own message loop, so the app is not borrowed while it is open.
    let Some(entries) = with_app(|app| app.menu_entries()) else { return };
    let cmd = menu::show(hwnd, at, entries, i18n::is_rtl());
    // Cards are opened outside the app borrow, since their window messages may need the app.
    let config = || with_app(|app| app.config.clone());
    match cmd {
        0 => {}
        menu::CUSTOM | menu::UNTIL => {
            if let Some(c) = config() {
                let tab = if cmd == menu::UNTIL { new_timer::UNTIL } else { new_timer::DURATION };
                new_timer::open(tab, c.last_custom_minutes, c.default_minutes, c.maximum_minutes);
            }
        }
        menu::SETTINGS => {
            if let Some(c) = config() {
                settings::open(&c);
            }
        }
        _ => _ = with_app(|app| app.on_command(cmd)),
    }
}

/// Stops the chime and its one-minute limit.
fn silence(hwnd: HWND) {
    sound::stop();
    let _ = unsafe { KillTimer(Some(hwnd), ALARM_TIMER_ID) };
}

fn low(v: usize) -> u32 {
    (v & 0xFFFF) as u32
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(done) = menu::handle(msg, lparam) {
        return done;
    }
    match msg {
        WM_TIMER if wparam.0 == TICK_TIMER_ID => _ = with_app(App::on_tick),
        WM_TIMER if wparam.0 == ALARM_TIMER_ID => silence(hwnd),
        WM_TIMER if wparam.0 == PULSE_TIMER_ID => _ = with_app(App::on_pulse),
        WM_HOTKEY if wparam.0 == HOTKEY_ID as usize => _ = with_app(App::on_click),
        WM_POWERBROADCAST if wparam.0 == PBT_APMRESUMEAUTOMATIC as usize => _ = with_app(App::on_resume),
        WM_DPICHANGED | WM_DISPLAYCHANGE => _ = with_app(App::on_dpi_change),
        tray::CALLBACK => match low(lparam.0 as usize) {
            NIN_POPUPOPEN => {
                let at = POINT { x: low(wparam.0) as i16 as i32, y: (wparam.0 >> 16 & 0xFFFF) as i16 as i32 };
                let rect = with_app(|app| app.tray.rect()).flatten();
                if !hover::open(rect, at) {
                    _ = with_app(|app| app.tray.set_custom_popup(false));
                }
            }
            NIN_POPUPCLOSE => hover::close(),
            NIN_SELECT | NIN_KEYSELECT => {
                hover::close();
                _ = with_app(App::on_click);
            }
            NIN_BALLOONUSERCLICK => pill::snooze(), // the notification says "click here to snooze"
            WM_CONTEXTMENU => {
                hover::close();
                // NOTIFYICON_VERSION_4: the anchor point comes in wParam.
                let at = POINT { x: low(wparam.0) as i16 as i32, y: (wparam.0 >> 16 & 0xFFFF) as i16 as i32 };
                show_menu(hwnd, at);
            }
            _ => {}
        },
        WM_DEFERRED => {
            for f in DEFERRED.with_borrow_mut(std::mem::take) {
                f();
            }
        }
        WM_DESTROY => {
            silence(hwnd);
            hover::close_now();
            card::close_all();
            unsafe { PostQuitMessage(0) }
        }
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => _ = with_app(App::on_taskbar_created),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

fn message_box(text: &str) {
    box_with(text, MB_OK | MB_ICONINFORMATION);
}

fn box_with(text: &str, mut style: MESSAGEBOX_STYLE) {
    let text = windows::core::HSTRING::from(text);
    if i18n::is_rtl() {
        style |= MB_RTLREADING | MB_RIGHT;
    }
    unsafe { MessageBoxW(None, &text, w!("TickTray"), style) };
}

fn main() {
    // A panic in the release build aborts, but the hook still runs first.
    std::panic::set_hook(Box::new(|info| {
        let payload = info.payload();
        let msg = if let Some(s) = payload.downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = payload.downcast_ref::<String>() {
            s.clone()
        } else {
            "Box<dyn Any>".to_string()
        };
        let at = info.location().map_or_else(|| "unknown".to_string(), |l| format!("{}:{}", l.file(), l.line()));
        log::error(&format!("Unhandled panic: {msg} at {at}"));
        box_with(&format!("{}\n\n{msg}", t("crash")), MB_OK | MB_ICONERROR);
    }));

    let loaded = config::load_checked();
    let mut cfg = loaded.config;
    let config_save_blocked = loaded.save_blocked;
    i18n::set_language(&cfg.language);

    // One TickTray per user session; the handle stays open until the process exits.
    let _mutex = unsafe { CreateMutexW(None, true, INSTANCE_MUTEX) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        message_box(t("already_running"));
        return;
    }
    log::info(&format!("TickTray {} started", env!("CARGO_PKG_VERSION")));

    cfg.start_with_windows = config::sync_autostart();
    let timer = Timer::restore(&cfg);

    let hwnd = unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = w!("TickTrayHost");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance.into(), lpszClassName: class, ..Default::default() });
        // A hidden top-level window (not message-only) so broadcasts like WM_POWERBROADCAST reach it.
        CreateWindowExW(WINDOW_EX_STYLE(0), class, w!("TickTray"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)
    };
    let Ok(hwnd) = hwnd else {
        log::error("could not create the host window");
        message_box(t("start_failed"));
        return;
    };
    HOST.set(Some(hwnd));
    TASKBAR_CREATED.store(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }, Ordering::Relaxed);

    // Ctrl+Alt+T from any app: same as clicking the tray icon.
    let mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
    if unsafe { RegisterHotKey(Some(hwnd), HOTKEY_ID, mods, u32::from(b'T')) }.is_err() {
        HOTKEY_TAKEN.store(true, Ordering::Relaxed);
        log::warning("Ctrl+Alt+T is already taken by another app; the global hotkey is off");
    }

    let tray = Tray::new(hwnd);
    tray.add();
    APP.with(|a| *a.borrow_mut() = Some(App { hwnd, config: cfg, config_save_blocked, timer, undo: None, pulse_started: None, tray }));
    with_app(App::after_change);
    // Ended while TickTray was closed: show it, but do not ring (as v0.3.4).
    with_app(|app| {
        if app.timer.state == State::Finished {
            app.announce(false);
        }
    });

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        if card::dialog_message(&msg) {
            continue; // Tab, Enter and Esc inside a card
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let _ = unsafe { UnregisterHotKey(Some(hwnd), HOTKEY_ID) };
    APP.with(|a| a.borrow_mut().take()); // removes the tray icon
    icon::release_factories();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn item_by_id<'a>(entries: &'a [Entry], target: u32) -> Option<(&'a str, bool)> {
        for e in entries {
            match e {
                Entry::Item { id, text, enabled, .. } if *id == target => return Some((text, *enabled)),
                Entry::Sub { items, .. } => {
                    if let Some(found) = item_by_id(items, target) {
                        return Some(found);
                    }
                }
                _ => {}
            }
        }
        None
    }

    #[test]
    fn low_extracts_lower_16_bits() {
        assert_eq!(low(0x1234_5678), 0x5678);
        assert_eq!(low(0), 0);
        assert_eq!(low(0xFFFF), 0xFFFF);
    }

    #[test]
    fn menu_entries_reflect_timer_states_recents_and_pomodoro() {
        let _guard = i18n::LANG_LOCK.lock().unwrap();
        i18n::set_language("en");
        let mut cfg = config::validate(&Value::Null);
        cfg.default_minutes = 20;
        cfg.default_snooze_minutes = 5;
        cfg.record_recent(15.0 * 60.0, "Tea");

        // Idle: Pause/Extend/Cancel disabled, Snooze and Pomodoro Next absent.
        let mut timer = Timer::default();
        let idle = build_menu_entries(&timer, &cfg);
        assert_eq!(item_by_id(&idle, menu::START_DEFAULT), Some(("Start timer (20 min)", true)));
        assert_eq!(item_by_id(&idle, menu::POMODORO), Some(("Pomodoro (25/5)", true)));
        assert_eq!(item_by_id(&idle, menu::RECENT), Some(("Tea (15 min)", true)));
        assert_eq!(item_by_id(&idle, menu::PAUSE_RESUME), Some(("Pause", false)));
        assert_eq!(item_by_id(&idle, menu::EXTEND), Some(("+5 min", false)));
        assert_eq!(item_by_id(&idle, menu::CANCEL), Some(("Cancel timer", false)));
        assert_eq!(item_by_id(&idle, menu::SNOOZE), None);
        assert_eq!(item_by_id(&idle, menu::POMODORO_NEXT), None);

        // Running Pomodoro: Pause/Extend/Cancel enabled, Pomodoro Next points to Short break 1/4.
        timer.start_pomodoro(&cfg);
        let running = build_menu_entries(&timer, &cfg);
        assert_eq!(item_by_id(&running, menu::PAUSE_RESUME), Some(("Pause", true)));
        assert_eq!(item_by_id(&running, menu::EXTEND), Some(("+5 min", true)));
        assert_eq!(item_by_id(&running, menu::CANCEL), Some(("Cancel timer", true)));
        assert_eq!(
            item_by_id(&running, menu::POMODORO_NEXT),
            Some(("Next phase (Short break 1/4, 5 min)", true))
        );

        // Paused: Pause turns into Resume.
        timer.toggle_pause();
        let paused = build_menu_entries(&timer, &cfg);
        assert_eq!(item_by_id(&paused, menu::PAUSE_RESUME), Some(("Resume", true)));

        // Finished: Pause disabled, Snooze appears, Extend/Cancel stay enabled.
        timer.state = State::Finished;
        let finished = build_menu_entries(&timer, &cfg);
        assert_eq!(item_by_id(&finished, menu::PAUSE_RESUME), Some(("Pause", false)));
        assert_eq!(item_by_id(&finished, menu::SNOOZE), Some(("Snooze (5 min)", true)));
        assert_eq!(item_by_id(&finished, menu::EXTEND), Some(("+5 min", true)));
        assert_eq!(item_by_id(&finished, menu::CANCEL), Some(("Cancel timer", true)));
    }

    #[test]
    fn tray_visual_maps_every_timer_state() {
        let _guard = i18n::LANG_LOCK.lock().unwrap();
        i18n::set_language("en");

        let mut timer = Timer::default();
        assert_eq!(tray_visual(&timer, None), (Face::Idle, "TickTray - Idle".into()));

        // Running (> 1 min) -> Face::Left with timer name in tooltip.
        timer.start(10.0 * 60.0, "Coffee");
        let (face, tip) = tray_visual(&timer, None);
        assert!(matches!(face, Face::Left(_, _)));
        assert!(tip.starts_with("Coffee "));

        // Running in last minute -> Face::LastMinute.
        timer.start(30.0, "");
        let (face, _) = tray_visual(&timer, None);
        assert!(matches!(face, Face::LastMinute(_, _)));

        // Paused -> Face::Paused with paused tooltip.
        timer.toggle_pause();
        let (face, tip) = tray_visual(&timer, None);
        assert!(matches!(face, Face::Paused(_)));
        assert!(tip.starts_with("Paused "));

        // Finished without pulse -> Face::Done.
        timer.state = State::Finished;
        assert_eq!(tray_visual(&timer, None), (Face::Done, "TickTray - Time's up!".into()));

        // Finished with expired pulse -> settles to Face::Done.
        let expired = Instant::now() - Duration::from_secs(PULSE_SECS + 1);
        assert_eq!(tray_visual(&timer, Some(expired)).0, Face::Done);

        // Finished mid-pulse -> Face::DonePulse.
        let mid = Instant::now() - Duration::from_millis(500);
        assert!(matches!(tray_visual(&timer, Some(mid)).0, Face::DonePulse(_)));
    }
}
