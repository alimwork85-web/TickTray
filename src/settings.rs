// The Settings card, laid out like settings_dialog.py of v0.3.4.
use crate::{
    card::{self, Content, Flow, Ui, r},
    config::{self, Config},
    i18n::t,
    parse,
};
use std::cell::Cell;
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::IsWindow};

const DEFAULT: u32 = 10;
const SNOOZE: u32 = 11;
const MAXIMUM: u32 = 12;
const SOUND: u32 = 13;
const AUTO: u32 = 14;
const LANGUAGE: u32 = 15;
const SAVE: u32 = 16;
const CANCEL: u32 = 17;

const W: f32 = 360.0;
const PAD: f32 = 24.0;
const ROW: f32 = 57.0;
const ROWS_TOP: f32 = 82.0;

thread_local! {
    static OPEN: Cell<Option<HWND>> = const { Cell::new(None) };
}

struct Settings {
    before: Config,
}

impl Settings {
    fn save(&self, ui: &Ui) -> Flow {
        // An empty or unreadable field keeps its old value; validate() clamps default and snooze to the maximum.
        let number = |id, old: i64| parse::western_digits(ui.value(id).trim()).parse().unwrap_or(old);
        let mut raw = self.before.to_json();
        raw["maximumMinutes"] = number(MAXIMUM, self.before.maximum_minutes).into();
        raw["defaultMinutes"] = number(DEFAULT, self.before.default_minutes).into();
        raw["defaultSnoozeMinutes"] = number(SNOOZE, self.before.default_snooze_minutes).into();
        raw["completionSound"] = ui.is_on(SOUND).into();
        raw["startWithWindows"] = ui.is_on(AUTO).into();
        raw["language"] = if ui.selected(LANGUAGE) == 1 { "en" } else { "ar" }.into();
        let chosen = config::validate(&raw);
        // The card closes before any message box, so the box is not hidden behind it.
        crate::defer(move || apply(chosen));
        Flow::Close
    }
}

/// Copies the settings (not the running timer) into the app, saves them and applies autostart and language.
fn apply(chosen: Config) {
    let failed = crate::with_app(|app| {
        let c = &mut app.config;
        c.default_minutes = chosen.default_minutes;
        c.default_snooze_minutes = chosen.default_snooze_minutes;
        c.maximum_minutes = chosen.maximum_minutes;
        c.completion_sound = chosen.completion_sound;
        c.start_with_windows = chosen.start_with_windows;
        c.language = chosen.language.clone();
        // Clamp and deduplicate in-memory recent timers against the new maximum_minutes.
        c.recent_timers = config::validate(&c.to_json()).recent_timers;
        crate::i18n::set_language(&c.language);
        let mut failed = false;
        if let Err(e) = config::save(c) {
            crate::log::error(&format!("failed to save settings: {e}"));
            failed = true;
        } else {
            app.config_save_blocked = false;
        }
        if config::get_autostart() != chosen.start_with_windows
            && let Err(e) = config::set_autostart(chosen.start_with_windows)
        {
            crate::log::error(&format!("failed to change autostart: {e}"));
            failed = true;
        }
        app.refresh();
        failed
    });
    if failed == Some(true) {
        crate::message_box(t("save_failed"));
    }
}

impl Content for Settings {
    fn click(&mut self, ui: &mut Ui, id: u32) -> Flow {
        match id {
            SAVE => self.save(ui),
            CANCEL => Flow::Close,
            _ => Flow::Stay,
        }
    }

    fn ok(&mut self, ui: &mut Ui) -> Flow {
        self.save(ui)
    }
}

pub fn open(cfg: &Config) {
    if let Some(hwnd) = OPEN.get().filter(|h| unsafe { IsWindow(Some(*h)) }.as_bool()) {
        card::raise(hwnd);
        return;
    }
    let cfg = cfg.clone();
    let hotkey_taken = crate::hotkey_taken();
    let extra = if hotkey_taken { 28.0 } else { 0.0 };
    let bottom = ROWS_TOP + 6.0 * ROW + extra;
    let spec = card::Spec { title: t("win_title"), width: W, height: bottom + 98.0, scroll_top: ROWS_TOP, scroll_bottom: bottom + 2.0, toast: false };
    let build = |ui: &mut Ui| {
        ui.text(r(PAD, 22.0, W - 2.0 * PAD, 30.0), t("s_title"), 21.0, true, false);
        ui.text(r(PAD, 52.0, W - 2.0 * PAD, 18.0), t("s_sub"), 11.5, false, true);
        let rows = [("s_default", "s_default_h"), ("s_snooze", "s_snooze_h"), ("s_max", "s_max_h"), ("s_sound", "s_sound_h"), ("s_auto", "s_auto_h"), ("s_lang", "s_lang_h")];
        for (i, (title, hint)) in rows.into_iter().enumerate() {
            let y = ROWS_TOP + i as f32 * ROW;
            ui.text(r(PAD, y + 8.0, 190.0, 22.0), t(title), 13.0, false, false);
            ui.text(r(PAD, y + 29.0, 190.0, 18.0), t(hint), 11.0, false, true);
            ui.add(0, r(PAD, y + ROW - 1.0, W - 2.0 * PAD, 1.0), card::Kind::Line);
        }
        let at = |i: usize, h: f32| ROWS_TOP + i as f32 * ROW + (ROW - h) / 2.0;
        let num = |ui: &mut Ui, id, i, v: i64| ui.field(id, r(W - PAD - 96.0, at(i, 34.0), 96.0, 34.0), &v.to_string(), true, t("min_suffix"), 5, "");
        num(ui, DEFAULT, 0, cfg.default_minutes);
        num(ui, SNOOZE, 1, cfg.default_snooze_minutes);
        num(ui, MAXIMUM, 2, cfg.maximum_minutes);
        ui.toggle(SOUND, r(W - PAD - 46.0, at(3, 26.0), 46.0, 26.0), cfg.completion_sound);
        ui.toggle(AUTO, r(W - PAD - 46.0, at(4, 26.0), 46.0, 26.0), cfg.start_with_windows);
        let lang = usize::from(cfg.language == "en");
        ui.segment(LANGUAGE, r(W - PAD - 138.0, at(5, 34.0), 138.0, 34.0), &["العربية", "English"], lang, true);
        if hotkey_taken {
            ui.text(r(PAD, ROWS_TOP + 6.0 * ROW + 6.0, W - 2.0 * PAD, 18.0), t("s_hotkey_taken"), 11.5, false, true);
        }
        let y = bottom + 14.0;
        let wide = (W - 2.0 * PAD - 10.0) * 2.0 / 3.0;
        ui.button(SAVE, r(PAD, y, wide, 38.0), t("save"), true);
        ui.button(CANCEL, r(PAD + wide + 10.0, y, W - 2.0 * PAD - wide - 10.0, 38.0), t("cancel"), false);
        ui.centered(r(PAD, y + 44.0, W - 2.0 * PAD, 18.0), &format!("TickTray v{}", env!("CARGO_PKG_VERSION")), 11.0, true);
    };
    OPEN.set(card::open(spec, build, Box::new(Settings { before: cfg.clone() })));
}
