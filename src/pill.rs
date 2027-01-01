// The Completion Pill and Undo Banner: small non-focus-stealing notices above the taskbar.
use crate::{
    card::{self, Content, Flow, Kind, Ui, r},
    core::wall_now,
    i18n::{self, finished_ago_text, minutes_text, t, tf},
    icon,
};
use std::cell::Cell;
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::IsWindow};

const SNOOZE: u32 = 10;
const STOP: u32 = 11;
const UNDO: u32 = 12;
const SUB_TEXT: u32 = 13;
const W: f32 = 468.0;
const H: f32 = 72.0;
const UNDO_TIMEOUT_MS: u32 = 6_000;
const ELAPSED_UPDATE_MS: u32 = 15_000;

thread_local! {
    static OPEN: Cell<Option<HWND>> = const { Cell::new(None) };
}

struct Pill {
    finished_at: f64,
}

impl Content for Pill {
    fn click(&mut self, _ui: &mut Ui, id: u32) -> Flow {
        match id {
            SNOOZE => snooze(),
            STOP => {
                crate::with_app(|app| {
                    app.timer.stop();
                    app.after_change();
                });
            }
            _ => return Flow::Stay,
        }
        Flow::Close
    }

    fn tick(&mut self, ui: &mut Ui) -> Flow {
        let elapsed = (wall_now() - self.finished_at).max(0.0);
        ui.set_text(SUB_TEXT, &finished_ago_text(elapsed));
        Flow::Stay
    }

    fn ok(&mut self, _ui: &mut Ui) -> Flow {
        snooze();
        Flow::Close
    }
}

struct UndoPill;

impl Content for UndoPill {
    fn click(&mut self, _ui: &mut Ui, id: u32) -> Flow {
        if id == UNDO {
            crate::with_app(|app| app.undo_replace());
            return Flow::Close;
        }
        Flow::Stay
    }

    fn tick(&mut self, ui: &mut Ui) -> Flow {
        ui.clear_tick();
        if open_hwnd() == Some(ui.hwnd) {
            crate::with_app(|app| app.clear_undo());
        }
        Flow::Close
    }

    fn ok(&mut self, _ui: &mut Ui) -> Flow {
        crate::with_app(|app| app.undo_replace());
        Flow::Close
    }
}

/// Snooze (or advance to the next Pomodoro phase), if the timer is still waiting at "time's up".
pub fn snooze() {
    crate::with_app(|app| {
        if app.timer.state == crate::core::State::Finished {
            if !app.timer.advance_pomodoro(&app.config) {
                app.timer.snooze(&app.config);
            }
            app.after_change();
        }
    });
}

fn open_hwnd() -> Option<HWND> {
    OPEN.get().filter(|h| unsafe { IsWindow(Some(*h)) }.as_bool())
}

/// Shows the pill for a finished timer, with completing-ring checkmark badge and live elapsed text.
pub fn open(name: &str, snooze_minutes: i64, finished_at: f64, next_pomodoro_minutes: Option<i64>) {
    if let Some(old) = open_hwnd() {
        card::close(old);
    }
    let title = if name.is_empty() { t("done").to_string() } else { name.to_string() };
    let sub = finished_ago_text((wall_now() - finished_at).max(0.0));
    let primary_text = match next_pomodoro_minutes {
        Some(next_m) => tf("pomo_next_btn", &[("mm", &minutes_text(next_m))]),
        None => tf("snooze", &[("mm", &minutes_text(snooze_minutes))]),
    };
    let spec = card::Spec { title: t("done"), width: W, height: H, scroll_top: 0.0, scroll_bottom: 0.0, toast: true };
    let build = |ui: &mut Ui| {
        let stop_w = 76.0;
        let snooze_w = 128.0;
        let badge_x = 16.0;
        let badge_s = 40.0;
        let text_x = badge_x + badge_s + 12.0;
        let text_w = W - text_x - 10.0 - snooze_w - 8.0 - stop_w - 14.0;
        ui.check_badge(r(badge_x, (H - badge_s) / 2.0, badge_s, badge_s));
        ui.text(r(text_x, 15.0, text_w, 22.0), &title, 14.0, true, false);
        ui.add(SUB_TEXT, r(text_x, 38.0, text_w, 18.0), Kind::Text { text: sub, size: 11.5, bold: false, muted: true, center: false });
        ui.button(SNOOZE, r(W - 14.0 - stop_w - 8.0 - snooze_w, (H - 36.0) / 2.0, snooze_w, 36.0), &primary_text, true);
        ui.button(STOP, r(W - 14.0 - stop_w, (H - 36.0) / 2.0, stop_w, 36.0), t("stop_alarm"), false);
        ui.set_tick(ELAPSED_UPDATE_MS);
    };
    OPEN.set(card::open(spec, build, Box::new(Pill { finished_at })));
}

/// Shows a brief non-focus-stealing banner offering to undo replacing an active timer.
pub fn open_undo(prev_name: &str, prev_remaining: f64) {
    if let Some(old) = open_hwnd() {
        card::close(old);
    }
    let time = format!("{}{}", i18n::LRM, icon::format_time(prev_remaining));
    let sub = if prev_name.is_empty() {
        tf("replaced_sub", &[("time", &time)])
    } else {
        tf("replaced_sub_named", &[("name", prev_name), ("time", &time)])
    };
    let spec = card::Spec { title: t("replaced_title"), width: W, height: H, scroll_top: 0.0, scroll_bottom: 0.0, toast: true };
    let build = |ui: &mut Ui| {
        let undo_w = 96.0;
        let text_w = W - 18.0 - 12.0 - undo_w - 14.0;
        ui.text(r(18.0, 15.0, text_w, 22.0), t("replaced_title"), 13.5, true, false);
        ui.text(r(18.0, 38.0, text_w, 18.0), &sub, 11.5, false, true);
        ui.button(UNDO, r(W - 14.0 - undo_w, (H - 36.0) / 2.0, undo_w, 36.0), t("undo"), true);
        ui.set_tick(UNDO_TIMEOUT_MS);
    };
    OPEN.set(card::open(spec, build, Box::new(UndoPill)));
}

/// Hides the pill (the timer moved on).
pub fn close() {
    if let Some(h) = open_hwnd() {
        card::close(h);
    }
}
