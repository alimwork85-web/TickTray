// The Completion Pill: a small notice above the taskbar when a timer ends, with Snooze and Stop.
// It never takes the focus, so it shows over full-screen work and while Focus Assist is on.
use crate::{
    card::{self, Content, Flow, Ui, r},
    i18n::{minutes_text, t, tf},
};
use std::cell::Cell;
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::IsWindow};

const SNOOZE: u32 = 10;
const STOP: u32 = 11;
const W: f32 = 420.0;
const H: f32 = 64.0;

thread_local! {
    static OPEN: Cell<Option<HWND>> = const { Cell::new(None) };
}

struct Pill;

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

    fn ok(&mut self, _ui: &mut Ui) -> Flow {
        snooze();
        Flow::Close
    }
}

/// Snooze, if the timer is still waiting at "time's up".
pub fn snooze() {
    crate::with_app(|app| {
        if app.timer.state == crate::core::State::Finished {
            app.timer.snooze(&app.config);
            app.after_change();
        }
    });
}

fn open_hwnd() -> Option<HWND> {
    OPEN.get().filter(|h| unsafe { IsWindow(Some(*h)) }.as_bool())
}

/// Shows the pill for a finished timer, replacing one already shown.
pub fn open(name: &str, snooze_minutes: i64) {
    if let Some(old) = open_hwnd() {
        card::close(old);
    }
    let (title, sub) = if name.is_empty() { (t("done").to_string(), "TickTray".to_string()) } else { (name.to_string(), t("done").to_string()) };
    let snooze_text = tf("snooze", &[("mm", &minutes_text(snooze_minutes))]);
    let spec = card::Spec { title: t("done"), width: W, height: H, scroll_top: 0.0, scroll_bottom: 0.0, toast: true };
    let build = |ui: &mut Ui| {
        let stop_w = 76.0;
        let snooze_w = 128.0;
        let text_w = W - 18.0 - 12.0 - snooze_w - 8.0 - stop_w - 14.0;
        ui.text(r(18.0, 11.0, text_w, 22.0), &title, 14.0, true, false);
        ui.text(r(18.0, 33.0, text_w, 18.0), &sub, 11.5, false, true);
        ui.button(SNOOZE, r(W - 14.0 - stop_w - 8.0 - snooze_w, 14.0, snooze_w, 36.0), &snooze_text, true);
        ui.button(STOP, r(W - 14.0 - stop_w, 14.0, stop_w, 36.0), t("stop_alarm"), false);
    };
    OPEN.set(card::open(spec, build, Box::new(Pill)));
}

/// Hides the pill (the timer moved on).
pub fn close() {
    if let Some(h) = open_hwnd() {
        card::close(h);
    }
}
