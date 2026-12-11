// TickTray - system tray countdown timer (Rust rewrite, v0.4.0)
#![windows_subsystem = "windows"]

mod card;
mod config;
mod core;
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

use crate::core::{QUICK_MINUTES, State, Timer};
use config::Config;
use i18n::{minutes_text, t, tf};
use icon::Face;
use menu::Entry;
use std::{cell::{Cell, RefCell}, sync::atomic::{AtomicU32, Ordering}};
use tray::Tray;
use windows::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{Input::KeyboardAndMouse::*, Shell::{NIN_BALLOONUSERCLICK, NINF_KEY, NIN_SELECT}, WindowsAndMessaging::*},
    },
    core::w,
};

const HOTKEY_ID: i32 = 1;
const TICK_TIMER_ID: usize = 1;
const TICK_MS: u32 = 250;
const ALARM_TIMER_ID: usize = 2;
/// The chime stops by itself after a minute.
const ALARM_MS: u32 = 60_000;
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
/// Runs the work queued by `defer`.
const WM_DEFERRED: u32 = WM_APP + 2;

/// "TaskbarCreated": Explorer (re)started, so the tray icon must be added again.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

struct App {
    hwnd: HWND,
    config: Config,
    timer: Timer,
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
        if let Err(e) = config::save(&self.config) {
            log::error(&format!("failed to save config: {e}"));
        }
    }

    /// Persist the timer, run the 250 ms tick only while a timer is running, refresh the icon.
    fn after_change(&mut self) {
        if self.timer.state != State::Finished {
            silence(self.hwnd);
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
    }

    /// Icon and tooltip for the current state.
    fn refresh(&mut self) {
        let (face, tip) = match self.timer.state {
            State::Running | State::Paused => {
                let rem = self.timer.remaining();
                let total = self.timer.total_seconds;
                let fraction = if total > 0.0 { rem / total } else { 0.0 };
                // Whole degrees, so the icon is redrawn only when the arc visibly moves.
                let fraction = (fraction * 360.0).floor() / 360.0;
                let mut tip = format!("{}{}", i18n::LRM, icon::format_time(rem));
                if !self.timer.name.is_empty() {
                    tip = format!("{} {tip}", self.timer.name);
                }
                (Face::Left(fraction as f32, icon::label(rem)), tip)
            }
            State::Finished => (Face::Done, t("tip_done").to_string()),
            State::Idle => (Face::Idle, t("tip_idle").to_string()),
        };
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

    /// Time's up: chime (if on), a Windows notification, and the pill.
    fn announce(&mut self, ring: bool) {
        if ring {
            sound::play();
            unsafe { SetTimer(Some(self.hwnd), ALARM_TIMER_ID, ALARM_MS, None) };
        }
        let name = self.timer.name.clone();
        let text = if name.is_empty() { t("notif").to_string() } else { tf("notif_named", &[("name", &name)]) };
        self.tray.notify(&text);
        let snooze = self.config.default_snooze_minutes;
        defer(move || pill::open(&name, snooze));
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

    fn menu_entries(&self) -> Vec<Entry> {
        let state = self.timer.state;
        let active = self.timer.is_active();
        let item = |id, text: String, glyph, enabled| Entry::Item { id, text, glyph, enabled };
        let mut entries = vec![
            item(menu::START_DEFAULT, tf("start_default", &[("mm", &minutes_text(self.config.default_minutes))]), '\u{E768}', true),
            Entry::Sub {
                text: t("quick").into(),
                glyph: '\u{E945}',
                items: QUICK_MINUTES
                    .iter()
                    .enumerate()
                    .map(|(i, m)| item(menu::QUICK + i as u32, tf("quick_item", &[("mm", &minutes_text(*m))]), '\u{E916}', true))
                    .collect(),
            },
            item(menu::CUSTOM, t("custom").into(), '\u{E70F}', true),
            item(menu::UNTIL, t("until").into(), '\u{E823}', true),
            Entry::Separator,
        ];
        let paused = state == State::Paused;
        entries.push(item(
            menu::PAUSE_RESUME,
            t(if paused { "resume" } else { "pause" }).into(),
            if paused { '\u{E768}' } else { '\u{E769}' },
            active,
        ));
        entries.push(item(menu::EXTEND, t("extend5").into(), '\u{E710}', state != State::Idle));
        if state == State::Finished {
            let mm = minutes_text(self.config.default_snooze_minutes);
            entries.push(item(menu::SNOOZE, tf("snooze", &[("mm", &mm)]), '\u{E708}', true));
        }
        entries.push(item(menu::CANCEL, t("cancel_timer").into(), '\u{E711}', active));
        entries.push(Entry::Separator);
        entries.push(item(menu::SETTINGS, t("settings_menu").into(), '\u{E713}', true));
        entries.push(item(menu::QUIT, t("quit").into(), '\u{E7E8}', true));
        entries
    }

    fn on_command(&mut self, cmd: u32) {
        let cfg = &self.config;
        match cmd {
            menu::START_DEFAULT => self.timer.start_default(cfg),
            menu::PAUSE_RESUME => self.timer.toggle_pause(),
            menu::EXTEND => {
                if !self.timer.add_five_minutes(cfg) {
                    return;
                }
            }
            menu::SNOOZE => self.timer.snooze(cfg),
            menu::CANCEL => self.timer.stop(),
            menu::QUIT => {
                let _ = unsafe { DestroyWindow(self.hwnd) };
                return;
            }
            c if (menu::QUICK..menu::QUICK + QUICK_MINUTES.len() as u32).contains(&c) => {
                self.timer.start_minutes(QUICK_MINUTES[(c - menu::QUICK) as usize], "")
            }
            _ => return,
        }
        self.after_change();
    }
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
        WM_HOTKEY if wparam.0 == HOTKEY_ID as usize => _ = with_app(App::on_click),
        WM_POWERBROADCAST if wparam.0 == PBT_APMRESUMEAUTOMATIC as usize => _ = with_app(App::on_resume),
        tray::CALLBACK => match low(lparam.0 as usize) {
            NIN_SELECT | NIN_KEYSELECT => _ = with_app(App::on_click),
            NIN_BALLOONUSERCLICK => pill::snooze(), // the notification says "click here to snooze"
            WM_CONTEXTMENU => {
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

    let mut cfg = config::load();
    i18n::set_language(&cfg.language);

    // One TickTray per user session; the handle stays open until the process exits.
    let _mutex = unsafe { CreateMutexW(None, true, w!(r"Local\TickTray.SingleInstance")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        message_box(t("already_running"));
        return;
    }
    log::info(&format!("TickTray {} started", env!("CARGO_PKG_VERSION")));

    cfg.start_with_windows = config::get_autostart();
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
        log::warning("Ctrl+Alt+T is already taken by another app; the global hotkey is off");
    }

    let tray = Tray::new(hwnd);
    tray.add();
    APP.with(|a| *a.borrow_mut() = Some(App { hwnd, config: cfg, timer, tray }));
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
}
