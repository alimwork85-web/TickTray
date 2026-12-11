// TickTray - system tray countdown timer (Rust rewrite, v0.4.0)
#![windows_subsystem = "windows"]
// shortcut: snooze, quick times, autostart setter etc. have no caller until the tray menu (task 3); drop this then.
#![allow(dead_code)]

mod config;
mod core;
mod log;

use crate::core::{State, Timer};
use config::Config;
use std::cell::RefCell;
use windows::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

const HOTKEY_ID: i32 = 1;
const TICK_TIMER_ID: usize = 1;
const TICK_MS: u32 = 250;

struct App {
    hwnd: HWND,
    config: Config,
    timer: Timer,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

impl App {
    fn save_quietly(&self) {
        if let Err(e) = config::save(&self.config) {
            log::error(&format!("failed to save config: {e}"));
        }
    }

    /// Persist the timer and run the 250 ms tick only while a timer is running.
    fn after_change(&mut self) {
        self.timer.remember(&mut self.config);
        self.save_quietly();
        unsafe {
            if self.timer.state == State::Running {
                SetTimer(Some(self.hwnd), TICK_TIMER_ID, TICK_MS, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), TICK_TIMER_ID);
            }
        }
    }

    fn on_tick(&mut self) {
        if self.timer.tick() {
            self.after_change();
            // shortcut: no tray/alert yet; the completion pill and sound come in tasks 3 and 5.
        }
    }

    fn on_hotkey(&mut self) {
        self.timer.click(&self.config);
        self.after_change();
    }

    fn on_resume(&mut self) {
        self.timer.resync(self.config.timer_ends_at);
        self.on_tick();
    }
}

fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|a| {
        if let Some(app) = a.borrow_mut().as_mut() {
            f(app)
        }
    });
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wparam.0 == TICK_TIMER_ID => with_app(App::on_tick),
        WM_HOTKEY if wparam.0 == HOTKEY_ID as usize => with_app(App::on_hotkey),
        WM_POWERBROADCAST if wparam.0 == PBT_APMRESUMEAUTOMATIC as usize => with_app(App::on_resume),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

fn message_box(text: &str) {
    let text = windows::core::HSTRING::from(text);
    unsafe { MessageBoxW(None, &text, w!("TickTray"), MB_OK | MB_ICONINFORMATION) };
}

fn main() {
    let mut cfg = config::load();

    // One TickTray per user session; the handle stays open until the process exits.
    let _mutex = unsafe { CreateMutexW(None, true, w!(r"Local\TickTray.SingleInstance")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // shortcut: two hard-coded strings until i18n.rs lands.
        message_box(if cfg.language == "ar" {
            "TickTray يعمل بالفعل في منطقة الإشعارات."
        } else {
            "TickTray is already running in the system tray."
        });
        return;
    }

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
        return;
    };

    // Ctrl+Alt+T from any app: same as clicking the tray icon.
    let mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
    if unsafe { RegisterHotKey(Some(hwnd), HOTKEY_ID, mods, u32::from(b'T')) }.is_err() {
        log::warning("Ctrl+Alt+T is already taken by another app; the global hotkey is off");
    }

    APP.with(|a| *a.borrow_mut() = Some(App { hwnd, config: cfg, timer }));
    with_app(App::after_change);

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let _ = unsafe { UnregisterHotKey(Some(hwnd), HOTKEY_ID) };
}

