// The New Timer card: a Duration | Until tab pair, live preview, an optional name, Start and Cancel.
use crate::{
    card::{self, Content, Flow, Kind, Ui, r},
    i18n::{LRM, duration_text, minutes_text, t, tf},
    parse::{self, Typed},
};
use std::cell::Cell;
use windows::Win32::{Foundation::HWND, System::SystemInformation::GetLocalTime, UI::WindowsAndMessaging::IsWindow};

const TABS: u32 = 10;
const MINUTES: u32 = 11;
const CLOCK: u32 = 12;
const NAME: u32 = 13;
const ERROR: u32 = 14;
const START: u32 = 15;
const CANCEL: u32 = 16;
const MINUTES_LABEL: u32 = 17;
const CLOCK_LABEL: u32 = 18;
const PREVIEW: u32 = 19;

pub const DURATION: usize = 0;
pub const UNTIL: usize = 1;

thread_local! {
    static OPEN: Cell<Option<HWND>> = const { Cell::new(None) };
}

struct NewTimer {
    maximum: i64,
}

fn now_seconds() -> u32 {
    let st = unsafe { GetLocalTime() };
    (st.wHour as u32 * 60 + st.wMinute as u32) * 60 + st.wSecond as u32
}

/// Live preview line while typing: "Ends 14:30, in 25 min" (explicitly noting tomorrow when past).
pub fn preview_text(now_secs: u32, tab: usize, input: &str, maximum: i64) -> String {
    let format_clock_preview = |h: u32, m: u32| -> String {
        let secs = parse::seconds_until(now_secs, h, m);
        if secs as i64 > maximum * 60 {
            return String::new();
        }
        let target_secs = (h * 60 + m) * 60;
        let is_tomorrow = target_secs <= now_secs;
        let dur = if secs < 60 {
            t("less_than_min").to_owned()
        } else {
            duration_text(((secs as f64) / 60.0).ceil() as i64)
        };
        let time = format!("{LRM}{h:02}:{m:02}");
        if is_tomorrow {
            tf("preview_tomorrow", &[("time", &time), ("dur", &dur)])
        } else {
            tf("preview_today", &[("time", &time), ("dur", &dur)])
        }
    };

    if tab == UNTIL {
        return match parse::parse_clock(input) {
            Some((h, m)) => format_clock_preview(h, m),
            None => String::new(),
        };
    }

    match parse::parse_duration(input) {
        Some(Typed::Minutes(m)) if m <= maximum => {
            let total = now_secs as u64 + m as u64 * 60;
            let days = total / 86_400;
            let day_secs = (total % 86_400) as u32;
            let time = format!("{LRM}{:02}:{:02}", day_secs / 3600, (day_secs % 3600) / 60);
            let dur = duration_text(m);
            if days == 1 {
                tf("preview_tomorrow", &[("time", &time), ("dur", &dur)])
            } else {
                tf("preview_today", &[("time", &time), ("dur", &dur)])
            }
        }
        Some(Typed::Clock(h, m)) => format_clock_preview(h, m),
        _ => String::new(),
    }
}

fn update_preview(ui: &mut Ui, maximum: i64) {
    let tab = ui.selected(TABS);
    let input = ui.value(if tab == UNTIL { CLOCK } else { MINUTES });
    let text = preview_text(now_seconds(), tab, &input, maximum);
    ui.set_text(PREVIEW, &text);
    ui.show(PREVIEW, !text.is_empty());
}

fn show_tab(ui: &mut Ui, tab: usize, maximum: i64) {
    let until = tab == UNTIL;
    ui.show(MINUTES_LABEL, !until);
    ui.show(MINUTES, !until);
    ui.show(CLOCK_LABEL, until);
    ui.show(CLOCK, until);
    ui.set_error(ERROR, "");
    update_preview(ui, maximum);
    ui.focus(if until { CLOCK } else { MINUTES });
}

impl NewTimer {
    fn show_error(&self, ui: &mut Ui, field_id: u32, msg: &str) -> Flow {
        ui.show(PREVIEW, false);
        ui.set_error(ERROR, msg);
        ui.shake(field_id);
        ui.focus(field_id);
        Flow::Stay
    }

    fn until(&self, ui: &mut Ui, field_id: u32, h: u32, m: u32, name: &str) -> Flow {
        let seconds = parse::seconds_until(now_seconds(), h, m);
        if seconds as i64 > self.maximum * 60 {
            let msg = tf("until_too_long", &[("mm", &minutes_text(self.maximum))]);
            return self.show_error(ui, field_id, &msg);
        }
        crate::with_app(|app| {
            app.start_timer(seconds as f64, name);
        });
        Flow::Close
    }

    fn start(&self, ui: &mut Ui) -> Flow {
        let name = ui.value(NAME);
        if ui.selected(TABS) == UNTIL {
            return match parse::parse_clock(&ui.value(CLOCK)) {
                Some((h, m)) => self.until(ui, CLOCK, h, m, &name),
                None => self.show_error(ui, CLOCK, t("bad_clock")),
            };
        }
        match parse::parse_duration(&ui.value(MINUTES)) {
            Some(Typed::Minutes(m)) if m > self.maximum => {
                let msg = tf("until_too_long", &[("mm", &minutes_text(self.maximum))]);
                self.show_error(ui, MINUTES, &msg)
            }
            Some(Typed::Minutes(m)) => {
                crate::with_app(|app| {
                    app.config.last_custom_minutes = m;
                    app.start_minutes(m, &name);
                });
                Flow::Close
            }
            Some(Typed::Clock(h, m)) => self.until(ui, MINUTES, h, m, &name),
            None => self.show_error(ui, MINUTES, t("bad_minutes")),
        }
    }
}

impl Content for NewTimer {
    fn click(&mut self, ui: &mut Ui, id: u32) -> Flow {
        match id {
            TABS => {
                show_tab(ui, ui.selected(TABS), self.maximum);
                Flow::Stay
            }
            START => self.start(ui),
            CANCEL => Flow::Close,
            _ => Flow::Stay,
        }
    }

    fn changed(&mut self, ui: &mut Ui, id: u32) {
        if id == MINUTES || id == CLOCK {
            ui.set_error(ERROR, "");
            update_preview(ui, self.maximum);
        }
    }

    fn tick(&mut self, ui: &mut Ui) -> Flow {
        // Keep the live end time fresh if the card stays open across a minute boundary.
        let has_error = ui.items.iter().any(|i| i.id == ERROR && matches!(&i.kind, Kind::Error { text } if !text.is_empty()));
        if !has_error {
            update_preview(ui, self.maximum);
        }
        Flow::Stay
    }

    fn ok(&mut self, ui: &mut Ui) -> Flow {
        self.start(ui)
    }
}

/// Opens the card on `tab`, or brings the open one forward on that tab.
pub fn open(tab: usize, last_minutes: i64, default_minutes: i64, maximum: i64) {
    if let Some(hwnd) = OPEN.get().filter(|h| unsafe { IsWindow(Some(*h)) }.as_bool()) {
        card::raise(hwnd);
        card::with_ui(hwnd, |ui| {
            ui.select_segment(TABS, tab);
            show_tab(ui, tab, maximum);
        });
        return;
    }
    let clock = {
        let at = (now_seconds() / 60 + default_minutes.max(0) as u32) % (24 * 60);
        format!("{:02}:{:02}", at / 60, at % 60)
    };
    let spec = card::Spec { title: t("new_title"), width: 340.0, height: 318.0, scroll_top: 56.0, scroll_bottom: 250.0, toast: false };
    let build = |ui: &mut Ui| {
        ui.text(r(24.0, 22.0, 292.0, 30.0), t("new_title"), 21.0, true, false);
        ui.segment(TABS, r(24.0, 62.0, 292.0, 34.0), &[t("tab_minutes"), t("tab_until")], tab, false);
        ui.add(MINUTES_LABEL, r(24.0, 108.0, 292.0, 22.0), Kind::Text { text: t("custom_label").into(), size: 13.0, bold: false, muted: false, center: false });
        ui.add(CLOCK_LABEL, r(24.0, 108.0, 292.0, 22.0), Kind::Text { text: t("until_label").into(), size: 13.0, bold: false, muted: false, center: false });
        let minutes = last_minutes.clamp(1, maximum).to_string();
        ui.field(MINUTES, r(24.0, 134.0, 292.0, 38.0), &minutes, true, t("min_suffix"), 5, "");
        ui.field(CLOCK, r(24.0, 134.0, 292.0, 38.0), &clock, true, "", 5, "");
        ui.add(PREVIEW, r(24.0, 175.0, 292.0, 20.0), Kind::Text { text: String::new(), size: 12.0, bold: false, muted: true, center: false });
        ui.add(ERROR, r(24.0, 175.0, 292.0, 20.0), Kind::Error { text: String::new() });
        ui.field(NAME, r(24.0, 200.0, 292.0, 38.0), "", false, "", crate::config::NAME_MAX_CHARS as u32, t("name_label"));
        ui.button(START, r(24.0, 256.0, 186.0, 38.0), t("start"), true);
        ui.button(CANCEL, r(220.0, 256.0, 96.0, 38.0), t("cancel"), false);
        show_tab(ui, tab, maximum);
        ui.set_tick(15_000);
    };
    OPEN.set(card::open(spec, build, Box::new(NewTimer { maximum })));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::set_language;

    #[test]
    fn live_preview_today_tomorrow_and_arabic_plurals() {
        let _guard = crate::i18n::LANG_LOCK.lock().unwrap();
        let at = |h: u32, m: u32| (h * 60 + m) * 60;
        set_language("ar");
        assert_eq!(preview_text(at(14, 5), DURATION, "25", 1440), format!("ينتهي {LRM}14:30، بعد 25 دقيقة"));
        assert_eq!(preview_text(at(14, 5), DURATION, "1", 1440), format!("ينتهي {LRM}14:06، بعد دقيقة"));
        assert_eq!(preview_text(at(14, 5), DURATION, "2", 1440), format!("ينتهي {LRM}14:07، بعد دقيقتين"));
        assert_eq!(preview_text(at(14, 5), DURATION, "3", 1440), format!("ينتهي {LRM}14:08، بعد 3 دقائق"));
        assert_eq!(preview_text(at(23, 50), DURATION, "25", 1440), format!("ينتهي غدًا {LRM}00:15، بعد 25 دقيقة"));
        // Clock time already passed today -> clearly says tomorrow.
        assert_eq!(preview_text(at(15, 0), UNTIL, "14:00", 1440), format!("ينتهي غدًا {LRM}14:00، بعد 23 ساعة"));
        assert_eq!(preview_text(at(14, 5), UNTIL, "14:30", 1440), format!("ينتهي {LRM}14:30، بعد 25 دقيقة"));
        // Invalid or over max returns empty.
        assert_eq!(preview_text(at(14, 5), DURATION, "abc", 1440), "");
        assert_eq!(preview_text(at(14, 5), DURATION, "2000", 1440), "");

        set_language("en");
        assert_eq!(preview_text(at(14, 5), DURATION, "25", 1440), format!("Ends {LRM}14:30, in 25 min"));
        assert_eq!(preview_text(at(15, 0), UNTIL, "14:00", 1440), format!("Ends tomorrow {LRM}14:00, in 23 h"));
    }
}
