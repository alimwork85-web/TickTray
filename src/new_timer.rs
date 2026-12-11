// The New Timer card: a Duration | Until tab pair, an optional name, Start and Cancel.
use crate::{
    card::{self, Content, Flow, Kind, Ui, r},
    i18n::{minutes_text, t, tf},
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

fn show_tab(ui: &mut Ui, tab: usize) {
    let until = tab == UNTIL;
    ui.show(MINUTES_LABEL, !until);
    ui.show(MINUTES, !until);
    ui.show(CLOCK_LABEL, until);
    ui.show(CLOCK, until);
    ui.set_error(ERROR, "");
    ui.focus(if until { CLOCK } else { MINUTES });
}

impl NewTimer {
    fn too_long(&self, ui: &mut Ui) -> Flow {
        ui.set_error(ERROR, &tf("until_too_long", &[("mm", &minutes_text(self.maximum))]));
        Flow::Stay
    }

    fn until(&self, ui: &mut Ui, h: u32, m: u32, name: &str) -> Flow {
        let seconds = parse::seconds_until(now_seconds(), h, m);
        if seconds as i64 > self.maximum * 60 {
            return self.too_long(ui);
        }
        crate::with_app(|app| {
            app.timer.start(seconds as f64, name);
            app.after_change();
        });
        Flow::Close
    }

    fn start(&self, ui: &mut Ui) -> Flow {
        let name = ui.value(NAME);
        if ui.selected(TABS) == UNTIL {
            return match parse::parse_clock(&ui.value(CLOCK)) {
                Some((h, m)) => self.until(ui, h, m, &name),
                None => {
                    ui.set_error(ERROR, t("bad_clock"));
                    ui.focus(CLOCK);
                    Flow::Stay
                }
            };
        }
        match parse::parse_duration(&ui.value(MINUTES)) {
            Some(Typed::Minutes(m)) if m > self.maximum => self.too_long(ui),
            Some(Typed::Minutes(m)) => {
                crate::with_app(|app| {
                    app.config.last_custom_minutes = m;
                    app.timer.start_minutes(m, &name);
                    app.after_change();
                });
                Flow::Close
            }
            Some(Typed::Clock(h, m)) => self.until(ui, h, m, &name),
            None => {
                ui.set_error(ERROR, t("bad_minutes"));
                ui.focus(MINUTES);
                Flow::Stay
            }
        }
    }
}

impl Content for NewTimer {
    fn click(&mut self, ui: &mut Ui, id: u32) -> Flow {
        match id {
            TABS => {
                show_tab(ui, ui.selected(TABS));
                Flow::Stay
            }
            START => self.start(ui),
            CANCEL => Flow::Close,
            _ => Flow::Stay,
        }
    }

    fn changed(&mut self, ui: &mut Ui, _id: u32) {
        ui.set_error(ERROR, "");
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
            if let Some(Kind::Segment { selected, .. }) = ui.kind_mut(TABS) {
                *selected = tab;
            }
            show_tab(ui, tab);
        });
        return;
    }
    let clock = {
        let at = (now_seconds() / 60 + default_minutes.max(0) as u32) % (24 * 60);
        format!("{:02}:{:02}", at / 60, at % 60)
    };
    let spec = card::Spec { title: t("new_title"), width: 340.0, height: 314.0, scroll_top: 56.0, scroll_bottom: 246.0, toast: false };
    let build = |ui: &mut Ui| {
        ui.text(r(24.0, 22.0, 292.0, 30.0), t("new_title"), 21.0, true, false);
        ui.segment(TABS, r(24.0, 62.0, 292.0, 34.0), &[t("tab_minutes"), t("tab_until")], tab, false);
        ui.add(MINUTES_LABEL, r(24.0, 108.0, 292.0, 22.0), Kind::Text { text: t("custom_label").into(), size: 13.0, bold: false, muted: false, center: false });
        ui.add(CLOCK_LABEL, r(24.0, 108.0, 292.0, 22.0), Kind::Text { text: t("until_label").into(), size: 13.0, bold: false, muted: false, center: false });
        let minutes = last_minutes.clamp(1, maximum).to_string();
        ui.field(MINUTES, r(24.0, 134.0, 292.0, 38.0), &minutes, true, t("min_suffix"), 5, "");
        ui.field(CLOCK, r(24.0, 134.0, 292.0, 38.0), &clock, true, "", 5, "");
        ui.add(ERROR, r(24.0, 174.0, 292.0, 20.0), Kind::Error { text: String::new() });
        ui.field(NAME, r(24.0, 198.0, 292.0, 38.0), "", false, "", crate::config::NAME_MAX_CHARS as u32, t("name_label"));
        ui.button(START, r(24.0, 252.0, 186.0, 38.0), t("start"), true);
        ui.button(CANCEL, r(220.0, 252.0, 96.0, 38.0), t("cancel"), false);
        show_tab(ui, tab);
    };
    OPEN.set(card::open(spec, build, Box::new(NewTimer { maximum })));
}
