// Floating cards: a WS_POPUP window painted with Direct2D, rounded and shadowed by DWM,
// faded and slid in/out (OutCubic), hosting theme-coloured Win32 EDIT fields.
// A card is a list of items laid out in DIPs (left-to-right; mirrored here in Arabic) plus a
// Content that reacts to clicks. When the screen is too short, the middle of the card scrolls
// (wheel, keys, scroll bar, drag) while the header and the buttons stay in view.
use std::{cell::{Cell, RefCell}, time::Instant};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dwm::*,
            Gdi::*,
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        },
        UI::{
            Controls::{EM_GETSEL, EM_SETCUEBANNER, EM_SETLIMITTEXT, EM_SETMARGINS, EM_SETSEL, WM_MOUSELEAVE},
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, PCWSTR, Result, w},
};

pub const ACCENT: u32 = 0x6366f1;
const ACCENT_HOVER: u32 = 0x7c7ff5;
const ERROR: u32 = 0xe5484d;

#[derive(Clone, Copy)]
pub struct Theme {
    card: u32,
    text: u32,
    muted: u32,
    field: u32,
    line: u32,
    off: u32,
    hover: u32,
}

// The palette of settings_dialog.py.
const LIGHT: Theme =
    Theme { card: 0xffffff, text: 0x1f2330, muted: 0x6b7280, field: 0xf1f2f8, line: 0xe5e7f0, off: 0xc9ccd8, hover: 0xe6e8f6 };
const DARK: Theme =
    Theme { card: 0x23252f, text: 0xeceef6, muted: 0x9aa0b4, field: 0x2f323f, line: 0x363948, off: 0x4a4e60, hover: 0x3a3d4d };

/// Apps mode (light/dark), as the settings window of v0.3.4 followed.
pub fn is_dark() -> bool {
    let mut value = 1u32;
    let mut size = size_of::<u32>() as u32;
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    found.is_ok() && value == 0
}

#[derive(Clone, Copy, Debug, Default)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub fn r(x: f32, y: f32, w: f32, h: f32) -> R {
    R { x, y, w, h }
}

impl R {
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
}

pub enum Kind {
    Text { text: String, size: f32, bold: bool, muted: bool, center: bool },
    /// Red helper text; empty means hidden.
    Error { text: String },
    Line,
    /// Animated completion badge: completing ring + drawing checkmark (Feature 3).
    CheckBadge { start: Instant },
    /// An EDIT in a rounded box; `ltr` keeps digits and clock times left-to-right; `suffix` follows the number.
    Field { edit: HWND, ltr: bool, suffix: String, shake_start: Option<Instant> },
    Toggle { on: bool, pos: f32, from: f32, start: Option<Instant> },
    /// Mutually exclusive options; `ltr` keeps their order in Arabic too; highlight slides smoothly.
    Segment { options: Vec<String>, selected: usize, ltr: bool, pos: f32, from: f32, start: Option<Instant> },
    Button { text: String, primary: bool },
}

pub struct Item {
    pub id: u32,
    pub r: R,
    pub kind: Kind,
    pub visible: bool,
    /// A zero-size child window that gives a drawn toggle, segment or button a place in the Tab order.
    pub proxy: Option<HWND>,
}

pub enum Flow {
    Stay,
    Close,
}

/// What a card does; the engine handles everything else.
pub trait Content {
    /// A button, toggle (already flipped) or segment (already selected) was used.
    fn click(&mut self, ui: &mut Ui, id: u32) -> Flow;
    /// The text of a field changed.
    fn changed(&mut self, _ui: &mut Ui, _id: u32) {}
    /// Optional periodic timer set via `Ui::set_tick`.
    fn tick(&mut self, _ui: &mut Ui) -> Flow {
        Flow::Stay
    }
    /// Enter.
    fn ok(&mut self, ui: &mut Ui) -> Flow;
}

pub struct Ui {
    pub hwnd: HWND,
    pub items: Vec<Item>,
    pub rtl: bool,
    width: f32,
    /// Design height; the window may be shorter, see `view_h`.
    height: f32,
    view_h: f32,
    /// Items with y in scroll_top..scroll_bottom scroll; below it they are pinned to the bottom.
    scroll_top: f32,
    scroll_bottom: f32,
    scroll: f32,
    theme: Theme,
    dpi: u32,
    font: HFONT,
    field_brush: HBRUSH,
    hover: Option<(u32, usize)>,
    pressed: Option<(u32, usize)>,
    thumb_drag: Option<(f32, f32)>,
    /// `(grab_y, start_scroll, started_dragging)` so touch/finger drag works anywhere in the scroll band.
    content_drag: Option<(f32, f32, bool)>,
    d2d: Option<ID2D1Factory>,
    rt: Option<ID2D1HwndRenderTarget>,
    write: Option<IDWriteFactory>,
    // open/close animation
    anim_start: Instant,
    window_animating: bool,
    closing: bool,
    origin_y: i32,
    /// The field to focus once the card is on screen.
    want_focus: Option<u32>,
    toast: bool,
}

const FRAME_TIMER: usize = 1;
const CONTENT_TICK_TIMER: usize = 2;
/// Window extra bytes: text and field colours, then the field brush (see WM_CTLCOLOREDIT).
const EXTRA_COLORS: WINDOW_LONG_PTR_INDEX = WINDOW_LONG_PTR_INDEX(0);
const EXTRA_BRUSH: WINDOW_LONG_PTR_INDEX = WINDOW_LONG_PTR_INDEX(8);
const WM_CARD_DESTROY: u32 = WM_APP + 20;
/// From a focus proxy: wParam = item id, lParam = 0 to use it, -1 / 1 to move a segment left / right.
const WM_CARD_KEY: u32 = WM_APP + 21;
/// From a focus proxy that gained (lParam 1) or lost (0) the focus: wParam = item id.
const WM_CARD_FOCUS: u32 = WM_APP + 22;
const PROXY_CLASS: PCWSTR = w!("TickTrayFocus");
const PROXY_TOGGLE: isize = 1;
const PROXY_SEGMENT: isize = 2;
const PROXY_BUTTON: isize = 3;
const OPEN_MS: f32 = 220.0;
const CLOSE_MS: f32 = 150.0;
const TOGGLE_MS: f32 = 160.0;
const SEGMENT_MS: f32 = 200.0;
const SHAKE_MS: f32 = 320.0;
const BADGE_RING_MS: f32 = 420.0;
const BADGE_CHECK_START_MS: f32 = 300.0;
const BADGE_CHECK_MS: f32 = 360.0;

fn out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn segment_slot(selected: usize, len: usize, rtl: bool, ltr: bool) -> f32 {
    if rtl && !ltr {
        len.saturating_sub(1).saturating_sub(selected) as f32
    } else {
        selected as f32
    }
}

fn shake_offset(start: Option<Instant>) -> f32 {
    let Some(s) = start else { return 0.0 };
    let p = s.elapsed().as_secs_f32() * 1000.0 / SHAKE_MS;
    if p >= 1.0 {
        return 0.0;
    }
    (p * 3.0 * std::f32::consts::TAU).sin() * (1.0 - p) * 6.0
}

fn color(c: u32) -> D2D1_COLOR_F {
    let ch = |s: u32| ((c >> s) & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: ch(16), g: ch(8), b: ch(0), a: 1.0 }
}

fn colorref(c: u32) -> COLORREF {
    COLORREF((c & 255) << 16 | c & 0xFF00 | c >> 16 & 255)
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

thread_local! {
    /// Open cards, for keyboard navigation in the message loop and for closing at exit.
    static OPEN: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
}

struct State {
    ui: Ui,
    content: Box<dyn Content>,
}

// ---- building -------------------------------------------------------------------------------------------

impl Ui {
    fn px(&self, v: f32) -> i32 {
        (v * self.dpi as f32 / 96.0).round() as i32
    }

    fn dip(&self, v: i32) -> f32 {
        v as f32 * 96.0 / self.dpi as f32
    }

    pub fn add(&mut self, id: u32, r: R, kind: Kind) {
        let proxy = match &kind {
            Kind::Toggle { .. } => self.proxy(id, PROXY_TOGGLE, ""),
            Kind::Segment { .. } => self.proxy(id, PROXY_SEGMENT, ""),
            Kind::Button { text, .. } => self.proxy(id, PROXY_BUTTON, text),
            _ => None,
        };
        self.items.push(Item { id, r, kind, visible: true, proxy });
    }

    fn proxy(&self, id: u32, role: isize, label: &str) -> Option<HWND> {
        let h = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PROXY_CLASS,
                &HSTRING::from(label),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                0,
                0,
                0,
                0,
                Some(self.hwnd),
                Some(HMENU(id as usize as *mut _)),
                GetModuleHandleW(None).ok().map(|h| h.into()),
                None,
            )
        };
        match h {
            Ok(h) => {
                unsafe { SetWindowLongPtrW(h, GWLP_USERDATA, role) };
                Some(h)
            }
            Err(e) => {
                crate::log::error(&format!("could not create a focus proxy: {e}"));
                None
            }
        }
    }

    pub fn text(&mut self, r: R, text: &str, size: f32, bold: bool, muted: bool) {
        self.add(0, r, Kind::Text { text: text.into(), size, bold, muted, center: false });
    }

    pub fn centered(&mut self, r: R, text: &str, size: f32, muted: bool) {
        self.add(0, r, Kind::Text { text: text.into(), size, bold: false, muted, center: true });
    }

    /// An EDIT field. `digits` limits it to 0-9, `limit` caps its length, `cue` is the placeholder.
    pub fn field(&mut self, id: u32, r: R, value: &str, ltr: bool, suffix: &str, limit: u32, cue: &str) {
        let mut style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
        let mut ex = WS_EX_LTRREADING;
        if ltr && !suffix.is_empty() {
            // Flush right, so the suffix drawn after the EDIT sits next to the number.
            style |= WINDOW_STYLE(ES_RIGHT as u32);
        } else if ltr {
            style |= WINDOW_STYLE(ES_LEFT as u32);
        } else if self.rtl {
            ex = WS_EX_RTLREADING | WS_EX_RIGHT;
        }
        let edit = unsafe {
            CreateWindowExW(
                ex,
                w!("EDIT"),
                &HSTRING::from(value),
                style,
                0,
                0,
                0,
                0,
                Some(self.hwnd),
                Some(HMENU(id as usize as *mut _)),
                GetModuleHandleW(None).ok().map(|h| h.into()),
                None,
            )
        };
        let Ok(edit) = edit else {
            crate::log::error("could not create an edit field");
            return;
        };
        unsafe {
            SendMessageW(edit, WM_SETFONT, Some(WPARAM(self.font.0 as usize)), Some(LPARAM(0)));
            SendMessageW(edit, EM_SETLIMITTEXT, Some(WPARAM(limit as usize)), None);
            let margin = self.px(2.0) as usize;
            SendMessageW(edit, EM_SETMARGINS, Some(WPARAM((EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize)), Some(LPARAM((margin | margin << 16) as isize)));
            if !cue.is_empty() {
                let cue = HSTRING::from(cue);
                SendMessageW(edit, EM_SETCUEBANNER, Some(WPARAM(1)), Some(LPARAM(cue.as_ptr() as isize)));
            }
        }
        self.add(id, r, Kind::Field { edit, ltr, suffix: suffix.into(), shake_start: None });
    }

    pub fn toggle(&mut self, id: u32, r: R, on: bool) {
        let pos = if on { 1.0 } else { 0.0 };
        self.add(id, r, Kind::Toggle { on, pos, from: pos, start: None });
    }

    pub fn segment(&mut self, id: u32, r: R, options: &[&str], selected: usize, ltr: bool) {
        let options: Vec<String> = options.iter().map(|s| s.to_string()).collect();
        let pos = segment_slot(selected, options.len(), self.rtl, ltr);
        self.add(id, r, Kind::Segment { options, selected, ltr, pos, from: pos, start: None });
    }

    pub fn check_badge(&mut self, r: R) {
        self.add(0, r, Kind::CheckBadge { start: Instant::now() });
    }

    pub fn button(&mut self, id: u32, r: R, text: &str, primary: bool) {
        self.add(id, r, Kind::Button { text: text.into(), primary });
    }

    // ---- reading and changing ---------------------------------------------------------------------------

    fn item(&self, id: u32) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    #[allow(dead_code)]
    pub fn kind_mut(&mut self, id: u32) -> Option<&mut Kind> {
        self.item_mut(id).map(|i| &mut i.kind)
    }

    fn item_mut(&mut self, id: u32) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id)
    }

    fn edit_of(&self, id: u32) -> Option<HWND> {
        match self.item(id)?.kind {
            Kind::Field { edit, .. } => Some(edit),
            _ => None,
        }
    }

    pub fn value(&self, id: u32) -> String {
        let Some(edit) = self.edit_of(id) else { return String::new() };
        let mut buf = [0u16; 256];
        let n = unsafe { GetWindowTextW(edit, &mut buf) }.max(0) as usize;
        String::from_utf16_lossy(&buf[..n])
    }

    /// Rewrites Arabic-Indic and Persian digits typed into field `id` as 0-9, keeping the caret.
    fn western_field(&self, id: u32) {
        let Some(edit) = self.edit_of(id) else { return };
        let text = self.value(id);
        let western = crate::parse::western_digits(&text);
        if western == text {
            return;
        }
        unsafe {
            // Each digit is one UTF-16 unit before and after, so the selection offsets stay valid.
            let sel = SendMessageW(edit, EM_GETSEL, None, None).0 as u32;
            let _ = SetWindowTextW(edit, &HSTRING::from(western));
            SendMessageW(edit, EM_SETSEL, Some(WPARAM((sel & 0xFFFF) as usize)), Some(LPARAM((sel >> 16) as isize)));
        }
    }

    pub fn is_on(&self, id: u32) -> bool {
        matches!(self.item(id).map(|i| &i.kind), Some(Kind::Toggle { on: true, .. }))
    }

    pub fn selected(&self, id: u32) -> usize {
        match self.item(id).map(|i| &i.kind) {
            Some(Kind::Segment { selected, .. }) => *selected,
            _ => 0,
        }
    }

    pub fn set_error(&mut self, id: u32, message: &str) {
        if let Some(Item { kind: Kind::Error { text }, .. }) = self.item_mut(id) {
            *text = message.into();
        }
        self.invalidate();
    }

    pub fn set_text(&mut self, id: u32, message: &str) {
        if let Some(Item { kind: Kind::Text { text, .. }, .. }) = self.item_mut(id) {
            if *text == message {
                return;
            }
            *text = message.into();
        }
        self.invalidate();
    }

    /// Animates a brief horizontal error shake on field `id`.
    pub fn shake(&mut self, id: u32) {
        if let Some(Item { kind: Kind::Field { shake_start, .. }, .. }) = self.item_mut(id) {
            *shake_start = Some(Instant::now());
            self.run_frames();
        }
    }

    /// Programmatically selects a segment option with its sliding animation.
    pub fn select_segment(&mut self, id: u32, opt: usize) {
        let mut animate = false;
        if let Some(Item { kind: Kind::Segment { options, selected, pos, from, start, .. }, .. }) = self.item_mut(id) {
            let opt = opt.min(options.len().saturating_sub(1));
            if *selected != opt {
                *from = *pos;
                *selected = opt;
                *start = Some(Instant::now());
                animate = true;
            }
        }
        if animate {
            self.run_frames();
        }
    }

    pub fn show(&mut self, id: u32, visible: bool) {
        if let Some(item) = self.item_mut(id) {
            item.visible = visible;
            if let Some(p) = item.proxy {
                let _ = unsafe { ShowWindow(p, if visible { SW_SHOWNA } else { SW_HIDE }) };
            }
        }
        self.place_edits();
        self.invalidate();
    }

    /// Focus a field and select its text.
    pub fn focus(&mut self, id: u32) {
        self.want_focus = Some(id);
        if let Some(edit) = self.edit_of(id) {
            unsafe {
                let _ = SetFocus(Some(edit));
                SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            }
        }
    }

    pub fn invalidate(&self) {
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    pub fn set_tick(&self, ms: u32) {
        unsafe { SetTimer(Some(self.hwnd), CONTENT_TICK_TIMER, ms, None) };
    }

    #[allow(dead_code)]
    pub fn clear_tick(&self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), CONTENT_TICK_TIMER) };
    }

    // ---- geometry ---------------------------------------------------------------------------------------

    fn max_scroll(&self) -> f32 {
        (self.height - self.view_h).max(0.0)
    }

    /// Where an item is drawn now: mirrored in Arabic, scrolled, or pinned to the bottom.
    fn shown(&self, item: &Item) -> R {
        let mut rr = item.r;
        if self.rtl {
            rr.x = self.width - rr.x - rr.w;
        }
        if item.r.y >= self.scroll_bottom {
            rr.y -= self.max_scroll();
        } else if item.r.y >= self.scroll_top {
            rr.y -= self.scroll;
        }
        rr
    }

    fn scrolls(&self, item: &Item) -> bool {
        item.r.y >= self.scroll_top && item.r.y < self.scroll_bottom
    }

    /// The visible band of the scrolling part.
    fn clip(&self) -> (f32, f32) {
        (self.scroll_top, self.scroll_bottom - self.max_scroll())
    }

    fn fully_visible(&self, item: &Item) -> bool {
        if !self.scrolls(item) {
            return true;
        }
        let rr = self.shown(item);
        let (top, bottom) = self.clip();
        rr.y >= top - 0.5 && rr.y + rr.h <= bottom + 0.5
    }

    /// Scrolls so that item `id` is fully in view (keyboard focus moved to it).
    fn reveal(&mut self, id: u32) {
        let Some(item) = self.item(id) else { return };
        if !self.scrolls(item) {
            return;
        }
        let rr = self.shown(item);
        let (top, bottom) = self.clip();
        if rr.y < top {
            self.set_scroll(self.scroll - (top - rr.y) - 6.0);
        } else if rr.y + rr.h > bottom {
            self.set_scroll(self.scroll + (rr.y + rr.h - bottom) + 6.0);
        }
    }

    fn set_scroll(&mut self, v: f32) {
        let v = v.clamp(0.0, self.max_scroll());
        if (v - self.scroll).abs() > 0.01 {
            self.scroll = v;
            self.place_edits();
            self.invalidate();
        }
    }

    fn line_height(&self) -> i32 {
        let mut tm = TEXTMETRICW::default();
        unsafe {
            let dc = GetDC(Some(self.hwnd));
            let old = SelectObject(dc, self.font.into());
            let _ = GetTextMetricsW(dc, &mut tm);
            SelectObject(dc, old);
            ReleaseDC(Some(self.hwnd), dc);
        }
        tm.tmHeight.max(1)
    }

    fn text_px(&self, edit: HWND) -> i32 {
        let mut buf = [0u16; 256];
        let n = unsafe { GetWindowTextW(edit, &mut buf) }.max(0) as usize;
        let mut size = SIZE::default();
        unsafe {
            let dc = GetDC(Some(edit));
            let old = SelectObject(dc, self.font.into());
            let _ = GetTextExtentPoint32W(dc, &buf[..n], &mut size);
            SelectObject(dc, old);
            ReleaseDC(Some(edit), dc);
        }
        size.cx
    }

    fn suffix_w(&self, suffix: &str) -> f32 {
        let Some(write) = &self.write else { return 0.0 };
        if suffix.is_empty() {
            return 0.0;
        }
        text_layout(write, suffix, 13.0, false, 500.0, 40.0, false, false)
            .and_then(|l| unsafe {
                let mut m = DWRITE_TEXT_METRICS::default();
                l.GetMetrics(&mut m).map(|_| m.widthIncludingTrailingWhitespace)
            })
            .unwrap_or(0.0)
    }

    /// Moves each EDIT inside its box; a number with a suffix is centred together with it.
    fn place_edits(&self) {
        let line = self.line_height();
        for item in &self.items {
            let Kind::Field { edit, ltr, suffix, shake_start } = &item.kind else { continue };
            // Scrolled out of view: zero size, but still shown so Tab can reach it (and scroll it in).
            let in_view = self.fully_visible(item);
            let mut rr = self.shown(item);
            rr.x += shake_offset(*shake_start);
            let (x, y, h) = (self.px(rr.x), self.px(rr.y), self.px(rr.h));
            let pad = self.px(12.0);
            let top = y + (h - line) / 2;
            let (ex, ew) = if *ltr && !suffix.is_empty() {
                let num = self.text_px(*edit) + self.px(12.0);
                let total = num + self.px(self.suffix_w(suffix));
                (x + (self.px(rr.w) - total) / 2, num)
            } else if *ltr {
                let num = self.text_px(*edit) + self.px(12.0);
                (x + (self.px(rr.w) - num) / 2, num.min(self.px(rr.w) - 2 * pad))
            } else {
                (x + pad, self.px(rr.w) - 2 * pad)
            };
            unsafe {
                let (w, h) = if in_view { (ew.max(self.px(14.0)), line) } else { (0, 0) };
                let _ = SetWindowPos(*edit, None, ex, top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
                let _ = ShowWindow(*edit, if item.visible { SW_SHOWNA } else { SW_HIDE });
            }
        }
    }

    fn hit(&self, x: f32, y: f32) -> Option<(u32, usize)> {
        let (top, bottom) = self.clip();
        for item in self.items.iter().filter(|i| i.visible && i.id != 0) {
            if self.scrolls(item) && (y < top || y > bottom) {
                continue;
            }
            let rr = self.shown(item);
            if !rr.contains(x, y) {
                continue;
            }
            return match &item.kind {
                Kind::Segment { options, ltr, .. } => {
                    let n = options.len().max(1);
                    let mut i = (((x - rr.x) / rr.w) * n as f32) as usize;
                    if self.rtl && !ltr {
                        i = n - 1 - i.min(n - 1);
                    }
                    Some((item.id, i.min(n - 1)))
                }
                Kind::Text { .. } | Kind::Error { .. } | Kind::Line | Kind::CheckBadge { .. } => None,
                _ => Some((item.id, 0)),
            };
        }
        None
    }

    fn thumb(&self) -> Option<R> {
        let max = self.max_scroll();
        if max <= 0.0 {
            return None;
        }
        let (top, bottom) = self.clip();
        let track = bottom - top;
        let h = (track * track / (track + max)).max(24.0);
        let y = top + (track - h) * self.scroll / max;
        let x = if self.rtl { 3.0 } else { self.width - 9.0 };
        Some(r(x, y, 6.0, h))
    }
}

fn text_layout(
    write: &IDWriteFactory,
    text: &str,
    size: f32,
    bold: bool,
    w: f32,
    h: f32,
    rtl: bool,
    center: bool,
) -> Result<IDWriteTextLayout> {
    unsafe {
        let weight = if bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_REGULAR };
        let locale = if rtl { w!("ar-sa") } else { w!("en-us") };
        let f = write.CreateTextFormat(w!("Segoe UI"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, locale)?;
        f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        // Text longer than its box (a 40-character timer name) ends in "…" instead of being cut.
        let sign = write.CreateEllipsisTrimmingSign(&f)?;
        let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
        f.SetTrimming(&trim, &sign)?;
        if rtl {
            f.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
        }
        if center {
            f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        write.CreateTextLayout(&wide, &f, w.max(1.0), h.max(1.0))
    }
}

// ---- painting -------------------------------------------------------------------------------------------

impl Ui {
    fn paint(&mut self) -> Result<()> {
        if self.d2d.is_none() {
            self.d2d = Some(unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? });
        }
        if self.rt.is_none() {
            let d2d = self.d2d.as_ref().unwrap();
            let mut rc = RECT::default();
            unsafe { GetClientRect(self.hwnd, &mut rc)? };
            let props = D2D1_RENDER_TARGET_PROPERTIES { dpiX: self.dpi as f32, dpiY: self.dpi as f32, ..Default::default() };
            let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: self.hwnd,
                pixelSize: D2D_SIZE_U { width: rc.right as u32, height: rc.bottom as u32 },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            self.rt = Some(unsafe { d2d.CreateHwndRenderTarget(&props, &hwnd_props)? });
        }
        let d2d = self.d2d.clone().unwrap();
        let rt = self.rt.clone().unwrap();
        let write = self.write.clone().unwrap();
        let t = self.theme;
        unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&color(t.card)));
            let brush = |c: u32| rt.CreateSolidColorBrush(&color(c), None);
            let (top, bottom) = self.clip();
            for item in self.items.iter().filter(|i| i.visible) {
                let scrolls = self.scrolls(item);
                if scrolls {
                    rt.PushAxisAlignedClip(&r(0.0, top, self.width, bottom - top).d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
                }
                let rr = self.shown(item);
                let hover = |opt: usize| self.hover == Some((item.id, opt));
                let label = |text: &str, rr: R, size: f32, bold: bool, ink: u32, center: bool| -> Result<()> {
                    let l = text_layout(&write, text, size, bold, rr.w, rr.h, self.rtl, center)?;
                    let mut o = D2D1_ELLIPSE::default().point;
                    o.x = rr.x;
                    o.y = rr.y;
                    rt.DrawTextLayout(o, &l, &brush(ink)?, D2D1_DRAW_TEXT_OPTIONS_CLIP);
                    Ok(())
                };
                let rounded = |rr: R, radius: f32| D2D1_ROUNDED_RECT { rect: rr.d2d(), radiusX: radius, radiusY: radius };
                match &item.kind {
                    Kind::Text { text, size, bold, muted, center } => {
                        label(text, rr, *size, *bold, if *muted { t.muted } else { t.text }, *center)?
                    }
                    Kind::Error { text } if !text.is_empty() => label(text, rr, 12.0, false, ERROR, false)?,
                    Kind::Error { .. } => {}
                    Kind::Line => rt.FillRectangle(&r(rr.x, rr.y, rr.w, 1.0).d2d(), &brush(t.line)?),
                    Kind::CheckBadge { start } => {
                        let ms = start.elapsed().as_secs_f32() * 1000.0;
                        let ring_p = out_cubic(ms / BADGE_RING_MS);
                        let check_p = out_cubic((ms - BADGE_CHECK_START_MS) / BADGE_CHECK_MS);
                        let cx = rr.x + rr.w / 2.0;
                        let cy = rr.y + rr.h / 2.0;
                        let rad = rr.w.min(rr.h) / 2.0 - 2.5;
                        let sw = 3.0;
                        let pt = |x: f32, y: f32| {
                            let mut p = D2D1_ELLIPSE::default().point;
                            p.x = x;
                            p.y = y;
                            p
                        };
                        let ell = D2D1_ELLIPSE { point: pt(cx, cy), radiusX: rad, radiusY: rad };
                        // Soft translucent purple disc fading in as the ring completes.
                        let mut fill_col = color(ACCENT);
                        fill_col.a = 0.14 * ring_p;
                        let fill_brush = rt.CreateSolidColorBrush(&fill_col, None)?;
                        rt.FillEllipse(&ell, &fill_brush);
                        rt.DrawEllipse(&ell, &brush(t.line)?, sw, None);

                        let stops = [
                            D2D1_GRADIENT_STOP { position: 0.0, color: color(ACCENT) },
                            D2D1_GRADIENT_STOP { position: 1.0, color: color(0x8b3dd6) },
                        ];
                        let stop_col = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
                        let grad = rt.CreateLinearGradientBrush(
                            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: pt(cx - rad, cy - rad), endPoint: pt(cx + rad, cy + rad) },
                            None,
                            &stop_col,
                        )?;
                        let round = d2d.CreateStrokeStyle(
                            &D2D1_STROKE_STYLE_PROPERTIES {
                                startCap: D2D1_CAP_STYLE_ROUND,
                                endCap: D2D1_CAP_STYLE_ROUND,
                                lineJoin: D2D1_LINE_JOIN_ROUND,
                                ..Default::default()
                            },
                            None,
                        )?;
                        if ring_p >= 0.999 {
                            rt.DrawEllipse(&ell, &grad, sw, None);
                        } else if ring_p > 0.01 {
                            let angle = ring_p * std::f32::consts::TAU;
                            let path = d2d.CreatePathGeometry()?;
                            let sink = path.Open()?;
                            sink.BeginFigure(pt(cx, cy - rad), D2D1_FIGURE_BEGIN_HOLLOW);
                            sink.AddArc(&D2D1_ARC_SEGMENT {
                                point: pt(cx + rad * angle.sin(), cy - rad * angle.cos()),
                                size: D2D_SIZE_F { width: rad, height: rad },
                                rotationAngle: 0.0,
                                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                                arcSize: if ring_p > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                            });
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                            sink.Close()?;
                            rt.DrawGeometry(&path, &grad, sw, &round);
                        }
                        if check_p > 0.01 {
                            // Two-segment checkmark progressively drawn from p0 -> p1 -> p2.
                            let (x0, y0) = (cx - rad * 0.42, cy + rad * 0.04);
                            let (x1, y1) = (cx - rad * 0.08, cy + rad * 0.36);
                            let (x2, y2) = (cx + rad * 0.46, cy - rad * 0.32);
                            let l1 = ((x1 - x0).hypot(y1 - y0)).max(0.001);
                            let l2 = ((x2 - x1).hypot(y2 - y1)).max(0.001);
                            let dist = check_p * (l1 + l2);
                            let path = d2d.CreatePathGeometry()?;
                            let sink = path.Open()?;
                            sink.BeginFigure(pt(x0, y0), D2D1_FIGURE_BEGIN_HOLLOW);
                            if dist <= l1 {
                                let k = dist / l1;
                                sink.AddLine(pt(x0 + (x1 - x0) * k, y0 + (y1 - y0) * k));
                            } else {
                                sink.AddLine(pt(x1, y1));
                                let k = ((dist - l1) / l2).clamp(0.0, 1.0);
                                sink.AddLine(pt(x1 + (x2 - x1) * k, y1 + (y2 - y1) * k));
                            }
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                            sink.Close()?;
                            rt.DrawGeometry(&path, &grad, 2.8, &round);
                        }
                    }
                    Kind::Field { edit, ltr, suffix, shake_start } => {
                        let dx = shake_offset(*shake_start);
                        let fr = r(rr.x + dx, rr.y, rr.w, rr.h);
                        rt.FillRoundedRectangle(&rounded(fr, 9.0), &brush(t.field)?);
                        let focused = GetFocus() == *edit;
                        let shaking = shake_start.is_some();
                        if shaking || focused || hover(0) {
                            let ring = r(fr.x + 0.5, fr.y + 0.5, fr.w - 1.0, fr.h - 1.0);
                            let border_c = if shaking { ERROR } else if focused { ACCENT } else { t.line };
                            rt.DrawRoundedRectangle(&rounded(ring, 9.0), &brush(border_c)?, if shaking { 1.4 } else { 1.0 }, None);
                        }
                        if *ltr && !suffix.is_empty() {
                            // Right after the number, which place_edits centred with it.
                            let mut er = RECT::default();
                            let _ = GetWindowRect(*edit, &mut er);
                            let mut p = POINT { x: er.right, y: er.top };
                            let _ = ScreenToClient(self.hwnd, &mut p);
                            let x = self.dip(p.x);
                            let l = text_layout(&write, suffix, 13.0, false, 200.0, fr.h, false, false)?;
                            let mut o = D2D1_ELLIPSE::default().point;
                            o.x = x;
                            o.y = fr.y;
                            rt.DrawTextLayout(o, &l, &brush(t.muted)?, D2D1_DRAW_TEXT_OPTIONS_NONE);
                        }
                    }
                    Kind::Toggle { pos, .. } => {
                        // The knob slides from the left (off) to the right (on) in every language, as in v0.3.4.
                        let back = mix(t.off, ACCENT, *pos);
                        let pill = r(rr.x + rr.w - 46.0, rr.y + (rr.h - 26.0) / 2.0, 46.0, 26.0);
                        let pill = if self.rtl { r(rr.x, pill.y, 46.0, 26.0) } else { pill };
                        rt.FillRoundedRectangle(&rounded(pill, 13.0), &brush(back)?);
                        let knob = D2D1_ELLIPSE {
                            point: {
                                let mut p = D2D1_ELLIPSE::default().point;
                                p.x = pill.x + 13.0 + 20.0 * pos;
                                p.y = pill.y + 13.0;
                                p
                            },
                            radiusX: 10.0,
                            radiusY: 10.0,
                        };
                        rt.FillEllipse(&knob, &brush(0xffffff)?);
                    }
                    Kind::Segment { options, selected, ltr, pos, .. } => {
                        rt.FillRoundedRectangle(&rounded(rr, 10.0), &brush(t.field)?);
                        let n = options.len().max(1) as f32;
                        let ow = (rr.w - 6.0) / n;
                        // Hover highlight on non-selected cells.
                        for i in 0..options.len() {
                            if i != *selected && hover(i) {
                                let slot = segment_slot(i, options.len(), self.rtl, *ltr);
                                let cell = r(rr.x + 3.0 + ow * slot, rr.y + 3.0, ow, rr.h - 6.0);
                                rt.FillRoundedRectangle(&rounded(cell, 8.0), &brush(t.hover)?);
                            }
                        }
                        // Sliding selection pill.
                        let active = r(rr.x + 3.0 + ow * *pos, rr.y + 3.0, ow, rr.h - 6.0);
                        rt.FillRoundedRectangle(&rounded(active, 8.0), &brush(ACCENT)?);
                        for (i, text) in options.iter().enumerate() {
                            let slot = segment_slot(i, options.len(), self.rtl, *ltr);
                            let cell = r(rr.x + 3.0 + ow * slot, rr.y + 3.0, ow, rr.h - 6.0);
                            let blend = (1.0 - (slot - *pos).abs()).clamp(0.0, 1.0);
                            let ink = mix(t.text, 0xffffff, blend);
                            label(text, cell, 12.5, i == *selected, ink, true)?;
                        }
                    }
                    Kind::Button { text, primary } => {
                        let back = match (primary, hover(0)) {
                            (true, true) => ACCENT_HOVER,
                            (true, false) => ACCENT,
                            (false, true) => t.hover,
                            (false, false) => t.field,
                        };
                        rt.FillRoundedRectangle(&rounded(rr, 10.0), &brush(back)?);
                        label(text, rr, 13.0, *primary, if *primary { 0xffffff } else { t.text }, true)?;
                    }
                }
                if item.proxy.is_some_and(|p| GetFocus() == p) {
                    let (ring, radius) = match &item.kind {
                        Kind::Toggle { .. } => (r(rr.x, rr.y + (rr.h - 26.0) / 2.0, 46.0, 26.0), 13.0),
                        _ => (rr, 10.0),
                    };
                    let ring = r(ring.x - 3.0, ring.y - 3.0, ring.w + 6.0, ring.h + 6.0);
                    rt.DrawRoundedRectangle(&rounded(ring, radius + 3.0), &brush(ACCENT)?, 2.0, None);
                }
                if scrolls {
                    rt.PopAxisAlignedClip();
                }
            }
            if let Some(th) = self.thumb() {
                let (top, bottom) = self.clip();
                let sep = brush(t.line)?;
                rt.FillRectangle(&r(0.0, top, self.width, 1.0).d2d(), &sep);
                rt.FillRectangle(&r(0.0, bottom - 1.0, self.width, 1.0).d2d(), &sep);
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: th.d2d(), radiusX: 3.0, radiusY: 3.0 }, &brush(t.off)?);
            }
            match rt.EndDraw(None, None) {
                Err(e) if e.code() == D2DERR_RECREATE_TARGET => {
                    self.rt = None;
                    Ok(())
                }
                other => other,
            }
        }
    }

    /// Advances toggle, segment, shake, and badge animations; true while any is still moving.
    fn step_items(&mut self) -> bool {
        let mut moving = false;
        let mut needs_place = false;
        let rtl = self.rtl;
        for item in &mut self.items {
            match &mut item.kind {
                Kind::Toggle { on, pos, from, start: Some(s) } => {
                    let t = s.elapsed().as_secs_f32() * 1000.0 / TOGGLE_MS;
                    let end = if *on { 1.0 } else { 0.0 };
                    *pos = *from + (end - *from) * out_cubic(t);
                    if t >= 1.0 {
                        *pos = end;
                        *from = end;
                        item.kind = Kind::Toggle { on: *on, pos: end, from: end, start: None };
                    } else {
                        moving = true;
                    }
                }
                Kind::Segment { options, selected, ltr, pos, from, start } if start.is_some() => {
                    let t = start.unwrap().elapsed().as_secs_f32() * 1000.0 / SEGMENT_MS;
                    let end = segment_slot(*selected, options.len(), rtl, *ltr);
                    *pos = *from + (end - *from) * out_cubic(t);
                    if t >= 1.0 {
                        *pos = end;
                        *from = end;
                        *start = None;
                    } else {
                        moving = true;
                    }
                }
                Kind::Field { shake_start, .. } if shake_start.is_some() => {
                    let ms = shake_start.unwrap().elapsed().as_secs_f32() * 1000.0;
                    needs_place = true;
                    if ms >= SHAKE_MS {
                        *shake_start = None;
                    } else {
                        moving = true;
                    }
                }
                Kind::CheckBadge { start } => {
                    if start.elapsed().as_secs_f32() * 1000.0 < BADGE_CHECK_START_MS + BADGE_CHECK_MS {
                        moving = true;
                    }
                }
                _ => {}
            }
        }
        if needs_place {
            self.place_edits();
        }
        moving
    }

    /// Fade + slide; true while it runs. Stops touching window position once done so dragging sticks.
    fn step_window(&mut self) -> bool {
        if !self.window_animating {
            return false;
        }
        let ms = self.anim_start.elapsed().as_secs_f32() * 1000.0;
        let (t, alpha, dy) = if self.closing {
            let p = (ms / CLOSE_MS).clamp(0.0, 1.0);
            let e = out_cubic(p);
            (p, 1.0 - e, 12.0 * e)
        } else {
            let p = (ms / OPEN_MS).clamp(0.0, 1.0);
            let e = out_cubic(p);
            (p, e, 18.0 * (1.0 - e))
        };
        unsafe {
            let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), (alpha * 255.0).round() as u8, LWA_ALPHA);
            let mut wr = RECT::default();
            let _ = GetWindowRect(self.hwnd, &mut wr);
            let _ = SetWindowPos(self.hwnd, None, wr.left, self.origin_y + self.px(dy), 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        if t >= 1.0 {
            self.window_animating = false;
            if self.closing {
                let _ = unsafe { PostMessageW(Some(self.hwnd), WM_CARD_DESTROY, WPARAM(0), LPARAM(0)) };
            }
            return false;
        }
        true
    }

    fn start_close(&mut self) {
        if self.closing {
            return;
        }
        self.closing = true;
        self.clear_tick();
        self.window_animating = true;
        self.anim_start = Instant::now();
        let mut wr = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut wr) };
        self.origin_y = wr.top;
        self.run_frames();
    }

    fn run_frames(&self) {
        unsafe { SetTimer(Some(self.hwnd), FRAME_TIMER, 15, None) };
    }

    fn set_font(&mut self) {
        unsafe {
            if !self.font.is_invalid() {
                let _ = DeleteObject(self.font.into());
            }
            self.font = CreateFontW(-self.px(13.5), 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
            for item in &self.items {
                if let Kind::Field { edit, .. } = item.kind {
                    SendMessageW(edit, WM_SETFONT, Some(WPARAM(self.font.0 as usize)), Some(LPARAM(1)));
                }
            }
        }
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.font.into());
            let _ = DeleteObject(self.field_brush.into());
        }
    }
}

// ---- the window -----------------------------------------------------------------------------------------

pub struct Spec<'a> {
    pub title: &'a str,
    pub width: f32,
    pub height: f32,
    /// The part between these heights scrolls when the screen is too short.
    pub scroll_top: f32,
    pub scroll_bottom: f32,
    /// A notice: shown above the taskbar near the tray, never taking the focus or the taskbar.
    pub toast: bool,
}

/// Opens a card centred on the screen under the mouse. `build` adds the items; `content` reacts.
pub fn open(spec: Spec, build: impl FnOnce(&mut Ui), content: Box<dyn Content>) -> Option<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class = w!("TickTrayCard");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: class,
            cbWndExtra: 16,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc); // fails harmlessly when already registered
        let proxy_wc = WNDCLASSW { lpfnWndProc: Some(proxy_proc), hInstance: instance.into(), lpszClassName: PROXY_CLASS, ..Default::default() };
        RegisterClassW(&proxy_wc);

        // A notice goes on the primary monitor, where the tray is; a dialog where the mouse is.
        let mut at = POINT::default();
        if !spec.toast {
            let _ = GetCursorPos(&mut at);
        }
        let monitor = MonitorFromPoint(at, if spec.toast { MONITOR_DEFAULTTOPRIMARY } else { MONITOR_DEFAULTTONEAREST });
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut other) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut other);
        let work = info.rcWork;
        let scale = dpi as f32 / 96.0;
        let max_h = (work.bottom - work.top) as f32 / scale - 40.0;
        // Short screens keep the fixed parts plus at least 60 points of the scrolling part.
        let view_h = spec.height.min(max_h.max(spec.scroll_top + (spec.height - spec.scroll_bottom) + 60.0));
        let (w, h) = ((spec.width * scale).round() as i32, (view_h * scale).round() as i32);
        let (x, y) = if spec.toast {
            let gap = (12.0 * scale) as i32;
            (work.right - w - gap, work.bottom - h - gap)
        } else {
            (work.left + (work.right - work.left - w) / 2, work.top + (work.bottom - work.top - h) / 2)
        };
        let ex = if spec.toast { WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE } else { WS_EX_TOPMOST | WS_EX_LAYERED };

        let hwnd = CreateWindowExW(
            ex,
            class,
            &HSTRING::from(spec.title),
            WS_POPUP | WS_CLIPCHILDREN,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .ok()?;
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA);
        let corner = DWMWCP_ROUND.0 as u32;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const corner).cast(), 4);
        let dark = is_dark();
        let theme = if dark { DARK } else { LIGHT };
        let dark_mode: u32 = dark.into();
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark_mode).cast(), 4);

        let mut ui = Ui {
            hwnd,
            items: Vec::new(),
            rtl: crate::i18n::is_rtl(),
            width: spec.width,
            height: spec.height,
            view_h,
            scroll_top: spec.scroll_top,
            scroll_bottom: spec.scroll_bottom,
            scroll: 0.0,
            theme,
            dpi,
            font: HFONT::default(),
            field_brush: CreateSolidBrush(colorref(theme.field)),
            hover: None,
            pressed: None,
            thumb_drag: None,
            content_drag: None,
            d2d: None,
            rt: None,
            write: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok(),
            anim_start: Instant::now(),
            window_animating: true,
            closing: false,
            origin_y: y,
            want_focus: None,
            toast: spec.toast,
        };
        ui.set_font();
        SetWindowLongPtrW(hwnd, EXTRA_COLORS, (theme.text as u64 | (theme.field as u64) << 24) as isize);
        SetWindowLongPtrW(hwnd, EXTRA_BRUSH, ui.field_brush.0 as isize);
        build(&mut ui);
        ui.place_edits();
        let state = Box::new(State { ui, content });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
        OPEN.with_borrow_mut(|o| o.push(hwnd));

        if spec.toast {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }
        with_state(hwnd, |s| {
            s.ui.anim_start = Instant::now();
            if let Some(id) = s.ui.want_focus {
                s.ui.focus(id);
            }
            s.ui.step_window();
            s.ui.run_frames();
        });
        Some(hwnd)
    }
}

/// Brings an open card to the front.
pub fn raise(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Lets Tab, Enter and Esc work inside the open cards; true when the message was handled.
pub fn dialog_message(msg: &MSG) -> bool {
    // A copy: IsDialogMessageW may close a card, which edits OPEN.
    let open = OPEN.with_borrow(|o| o.clone());
    open.into_iter().any(|h| unsafe { (msg.hwnd == h || IsChild(h, msg.hwnd).as_bool()) && IsDialogMessageW(h, msg).as_bool() })
}

/// Closes a card with its exit animation; safe to call from inside any handler.
pub fn close(hwnd: HWND) {
    let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
}

/// Closes every card at once (the app is quitting).
pub fn close_all() {
    for h in OPEN.with_borrow(|o| o.clone()) {
        let _ = unsafe { DestroyWindow(h) };
    }
}

/// Runs `f` on an open card's items.
pub fn with_ui<T>(hwnd: HWND, f: impl FnOnce(&mut Ui) -> T) -> Option<T> {
    with_state(hwnd, |s| {
        let out = f(&mut s.ui);
        s.ui.place_edits();
        s.ui.invalidate();
        out
    })
}

thread_local! {
    /// True while a card handler runs: calls like SetFocus send messages back synchronously.
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f` on the card's state, or returns None (default handling) for a message sent while
/// another handler already holds it.
fn with_state<T>(hwnd: HWND, f: impl FnOnce(&mut State) -> T) -> Option<T> {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut State;
    if ptr.is_null() || BUSY.replace(true) {
        return None;
    }
    // Safety: set in open(), freed only in WM_NCDESTROY, used only on this thread, and BUSY
    // keeps this the only reference.
    let out = f(unsafe { &mut *ptr });
    BUSY.set(false);
    Some(out)
}

fn point(l: LPARAM) -> (i32, i32) {
    ((l.0 & 0xFFFF) as i16 as i32, (l.0 >> 16 & 0xFFFF) as i16 as i32)
}

/// A click (or Space / Enter / arrow) on item `id`; `opt` is the segment option.
fn use_item(s: &mut State, id: u32, opt: usize) {
    let Some(item) = s.ui.item_mut(id) else { return };
    match &mut item.kind {
        Kind::Toggle { on, pos, from, start } => {
            *on = !*on;
            *from = *pos;
            *start = Some(Instant::now());
            s.ui.run_frames();
        }
        Kind::Segment { selected, pos, from, start, .. } => {
            if *selected != opt {
                *from = *pos;
                *selected = opt;
                *start = Some(Instant::now());
                s.ui.run_frames();
            }
        }
        Kind::Field { .. } => return,
        _ => {}
    }
    let flow = s.content.click(&mut s.ui, id);
    act(s, flow);
}

/// Focus proxies: they draw nothing and only turn keys and focus changes into messages to the card.
extern "system" fn proxy_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let role = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    let post = |m: u32, l: isize| unsafe {
        if let Ok(parent) = GetParent(hwnd) {
            let _ = PostMessageW(Some(parent), m, WPARAM(GetDlgCtrlID(hwnd) as usize), LPARAM(l));
        }
    };
    match msg {
        WM_GETDLGCODE => {
            // A segment takes arrows; buttons take Enter; all proxies take scroll navigation keys.
            let key = (lp.0 != 0).then(|| unsafe { &*(lp.0 as *const MSG) });
            let enter = key.is_some_and(|m| m.message == WM_KEYDOWN && m.wParam.0 == VK_RETURN.0 as usize);
            let code = match role {
                PROXY_SEGMENT => DLGC_WANTARROWS,
                PROXY_BUTTON if enter => DLGC_WANTMESSAGE,
                _ => DLGC_WANTARROWS,
            };
            LRESULT(code as isize)
        }
        WM_KEYDOWN => {
            match VIRTUAL_KEY(wp.0 as u16) {
                VK_SPACE | VK_RETURN => post(WM_CARD_KEY, 0),
                VK_LEFT if role == PROXY_SEGMENT => post(WM_CARD_KEY, -1),
                VK_RIGHT if role == PROXY_SEGMENT => post(WM_CARD_KEY, 1),
                VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END => unsafe {
                    if let Ok(parent) = GetParent(hwnd) {
                        let _ = PostMessageW(Some(parent), WM_KEYDOWN, wp, lp);
                    }
                },
                _ => {}
            }
            LRESULT(0)
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            post(WM_CARD_FOCUS, (msg == WM_SETFOCUS) as isize);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn act(s: &mut State, flow: Flow) {
    if let Flow::Close = flow {
        s.ui.start_close();
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = match msg {
        WM_PAINT => with_state(hwnd, |s| {
            let mut ps = PAINTSTRUCT::default();
            unsafe { BeginPaint(hwnd, &mut ps) };
            if let Err(e) = s.ui.paint() {
                crate::log::error(&format!("card paint failed: {e}"));
            }
            let _ = unsafe { EndPaint(hwnd, &ps) };
            LRESULT(0)
        }),
        WM_ERASEBKGND => Some(LRESULT(1)),
        WM_SIZE => with_state(hwnd, |s| {
            if let Some(rt) = &s.ui.rt {
                let _ = unsafe { rt.Resize(&D2D_SIZE_U { width: (lp.0 & 0xFFFF) as u32, height: (lp.0 >> 16 & 0xFFFF) as u32 }) };
            }
            LRESULT(0)
        }),
        WM_TIMER if wp.0 == FRAME_TIMER => with_state(hwnd, |s| {
            let a = s.ui.step_window();
            let b = s.ui.step_items();
            if !a && !b {
                let _ = unsafe { KillTimer(Some(hwnd), FRAME_TIMER) };
            }
            s.ui.invalidate();
            LRESULT(0)
        }),
        WM_TIMER if wp.0 == CONTENT_TICK_TIMER => with_state(hwnd, |s| {
            if !s.ui.closing {
                let flow = s.content.tick(&mut s.ui);
                act(s, flow);
            }
            LRESULT(0)
        }),
        WM_ENTERSIZEMOVE => with_state(hwnd, |s| {
            if !s.ui.closing && s.ui.window_animating {
                s.ui.window_animating = false;
                let _ = unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA) };
            }
            LRESULT(0)
        }),
        WM_EXITSIZEMOVE => with_state(hwnd, |s| {
            let mut wr = RECT::default();
            let _ = unsafe { GetWindowRect(hwnd, &mut wr) };
            s.ui.origin_y = wr.top;
            LRESULT(0)
        }),
        // From the window's extra bytes, so it works inside other handlers too (focus changes repaint).
        WM_CTLCOLOREDIT => unsafe {
            let dc = HDC(wp.0 as *mut _);
            let colors = GetWindowLongPtrW(hwnd, EXTRA_COLORS) as u64;
            SetTextColor(dc, colorref(colors as u32 & 0xFFFFFF));
            SetBkColor(dc, colorref((colors >> 24) as u32 & 0xFFFFFF));
            Some(LRESULT(GetWindowLongPtrW(hwnd, EXTRA_BRUSH)))
        },
        WM_COMMAND => with_state(hwnd, |s| {
            let (id, code) = ((wp.0 & 0xFFFF) as u32, (wp.0 >> 16) as u32);
            match (id, code) {
                (1, _) if lp.0 == 0 => {
                    let flow = s.content.ok(&mut s.ui); // IDOK: Enter
                    act(s, flow);
                }
                (2, _) if lp.0 == 0 => s.ui.start_close(), // IDCANCEL: Esc
                (_, EN_CHANGE) => {
                    s.ui.western_field(id);
                    s.content.changed(&mut s.ui, id);
                    s.ui.place_edits();
                    s.ui.invalidate();
                }
                (_, EN_SETFOCUS) => {
                    s.ui.reveal(id);
                    s.ui.invalidate();
                }
                (_, EN_KILLFOCUS) => s.ui.invalidate(),
                _ => {}
            }
            LRESULT(0)
        }),
        WM_GETDLGCODE => Some(LRESULT(DLGC_WANTARROWS as isize)),
        WM_KEYDOWN => with_state(hwnd, |s| {
            let view = s.ui.view_h - (s.ui.height - s.ui.scroll_bottom) - s.ui.scroll_top;
            let step = match VIRTUAL_KEY(wp.0 as u16) {
                VK_UP => -40.0,
                VK_DOWN => 40.0,
                VK_PRIOR => -view,
                VK_NEXT => view,
                VK_HOME => -1e6,
                VK_END => 1e6,
                _ => return LRESULT(1),
            };
            s.ui.set_scroll(s.ui.scroll + step);
            LRESULT(0)
        })
        .filter(|r| r.0 == 0),
        WM_MOUSEWHEEL => with_state(hwnd, |s| {
            let delta = (wp.0 >> 16) as u16 as i16 as f32;
            s.ui.set_scroll(s.ui.scroll - delta / 120.0 * 48.0);
            LRESULT(0)
        }),
        WM_NCHITTEST => with_state(hwnd, |s| {
            // Plain background drags the card, unless it is the part that scrolls.
            let (sx, sy) = point(lp);
            let mut p = POINT { x: sx, y: sy };
            let _ = unsafe { ScreenToClient(hwnd, &mut p) };
            let (x, y) = (s.ui.dip(p.x), s.ui.dip(p.y));
            let (top, bottom) = s.ui.clip();
            let in_scroll = s.ui.max_scroll() > 0.0 && y >= top && y <= bottom;
            if s.ui.hit(x, y).is_some() || in_scroll {
                LRESULT(HTCLIENT as isize)
            } else {
                LRESULT(HTCAPTION as isize)
            }
        }),
        WM_MOUSEMOVE => with_state(hwnd, |s| {
            let (px, py) = point(lp);
            let (x, y) = (s.ui.dip(px), s.ui.dip(py));
            if let Some((grab, start)) = s.ui.thumb_drag {
                let (top, bottom) = s.ui.clip();
                let th = s.ui.thumb().map_or(1.0, |t| t.h);
                let per = s.ui.max_scroll() / ((bottom - top) - th).max(1.0);
                s.ui.set_scroll(start + (y - grab) * per);
            } else if let Some((grab, start, ref mut dragging)) = s.ui.content_drag {
                if !*dragging && (y - grab).abs() >= 6.0 {
                    *dragging = true;
                    s.ui.pressed = None;
                }
                if *dragging {
                    s.ui.set_scroll(start - (y - grab));
                }
            }
            let hover = s.ui.hit(x, y);
            if hover != s.ui.hover {
                s.ui.hover = hover;
                s.ui.invalidate();
                let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = unsafe { TrackMouseEvent(&mut tme) };
            }
            LRESULT(0)
        }),
        WM_MOUSELEAVE => with_state(hwnd, |s| {
            s.ui.hover = None;
            s.ui.invalidate();
            LRESULT(0)
        }),
        WM_SETCURSOR if (lp.0 & 0xFFFF) as u32 == HTCLIENT => with_state(hwnd, |s| {
            let hand = s.ui.hover.is_some_and(|(id, _)| !matches!(s.ui.item(id).map(|i| &i.kind), Some(Kind::Field { .. })));
            let cursor = if hand { IDC_HAND } else { IDC_ARROW };
            unsafe { SetCursor(LoadCursorW(None, cursor).ok()) };
            LRESULT(1)
        }),
        WM_LBUTTONDOWN => with_state(hwnd, |s| {
            let (px, py) = point(lp);
            let (x, y) = (s.ui.dip(px), s.ui.dip(py));
            unsafe {
                SetCapture(hwnd);
                if !s.ui.toast {
                    let _ = SetFocus(Some(hwnd));
                }
            }
            let (top, bottom) = s.ui.clip();
            let in_scroll = s.ui.max_scroll() > 0.0 && y >= top && y <= bottom;
            if s.ui.thumb().is_some_and(|t| x >= t.x - 6.0 && x <= t.x + t.w + 6.0 && y >= t.y && y <= t.y + t.h) {
                s.ui.thumb_drag = Some((y, s.ui.scroll));
            } else if let Some(hit) = s.ui.hit(x, y) {
                s.ui.pressed = Some(hit);
                if in_scroll {
                    s.ui.content_drag = Some((y, s.ui.scroll, false));
                }
                if let Some(Kind::Field { .. }) = s.ui.item(hit.0).map(|i| &i.kind) {
                    s.ui.focus(hit.0);
                }
            } else if in_scroll {
                s.ui.content_drag = Some((y, s.ui.scroll, true));
            }
            s.ui.invalidate();
            LRESULT(0)
        }),
        WM_LBUTTONUP => with_state(hwnd, |s| {
            let _ = unsafe { ReleaseCapture() };
            s.ui.thumb_drag = None;
            s.ui.content_drag = None;
            let (px, py) = point(lp);
            let hit = s.ui.hit(s.ui.dip(px), s.ui.dip(py));
            let pressed = s.ui.pressed.take();
            if let (Some((id, opt)), true) = (hit, hit == pressed) {
                use_item(s, id, opt);
            }
            s.ui.invalidate();
            LRESULT(0)
        }),
        WM_CARD_KEY => with_state(hwnd, |s| {
            let id = wp.0 as u32;
            let step = lp.0;
            let opt = match s.ui.item(id).map(|i| &i.kind) {
                Some(Kind::Segment { options, selected, ltr, .. }) if step != 0 => {
                    // Arrows move the way they point, also in a mirrored (Arabic) segment.
                    let step = if s.ui.rtl && !ltr { -step } else { step };
                    (*selected as isize + step).clamp(0, options.len() as isize - 1) as usize
                }
                Some(Kind::Segment { selected, .. }) => *selected,
                _ => 0,
            };
            if step == 0 || matches!(s.ui.item(id).map(|i| &i.kind), Some(Kind::Segment { selected, .. }) if *selected != opt) {
                use_item(s, id, opt);
            }
            s.ui.invalidate();
            LRESULT(0)
        }),
        WM_CARD_FOCUS => with_state(hwnd, |s| {
            if lp.0 == 1 {
                s.ui.reveal(wp.0 as u32);
            }
            s.ui.invalidate();
            LRESULT(0)
        }),
        WM_CLOSE => with_state(hwnd, |s| {
            s.ui.start_close();
            LRESULT(0)
        }),
        WM_DPICHANGED => with_state(hwnd, |s| {
            s.ui.dpi = (wp.0 & 0xFFFF) as u32;
            let rc = unsafe { &*(lp.0 as *const RECT) };
            let monitor = unsafe { MonitorFromRect(rc, MONITOR_DEFAULTTONEAREST) };
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = unsafe { GetMonitorInfoW(monitor, &mut info) };
            let work = info.rcWork;
            let scale = s.ui.dpi as f32 / 96.0;
            let max_h = (work.bottom - work.top) as f32 / scale - 40.0;
            s.ui.view_h = s.ui.height.min(max_h.max(s.ui.scroll_top + (s.ui.height - s.ui.scroll_bottom) + 60.0));
            s.ui.scroll = s.ui.scroll.clamp(0.0, s.ui.max_scroll());
            let w = (s.ui.width * scale).round() as i32;
            let h = (s.ui.view_h * scale).round() as i32;
            let x = rc.left.clamp(work.left, (work.right - w).max(work.left));
            let y = rc.top.clamp(work.top, (work.bottom - h).max(work.top));
            let _ = unsafe { SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE) };
            s.ui.origin_y = y;
            s.ui.rt = None; // recreated at the new size and DPI on the next paint
            s.ui.set_font();
            s.ui.place_edits();
            s.ui.invalidate();
            LRESULT(0)
        }),
        WM_CARD_DESTROY => {
            let _ = unsafe { DestroyWindow(hwnd) };
            Some(LRESULT(0))
        }
        WM_NCDESTROY => {
            OPEN.with_borrow_mut(|o| o.retain(|&h| h != hwnd));
            let ptr = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) } as *mut State;
            if !ptr.is_null() {
                drop(unsafe { Box::from_raw(ptr) });
            }
            None
        }
        _ => None,
    };
    handled.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wp, lp) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn rect_contains_half_open_bounds() {
        let box_r = r(10.0, 20.0, 100.0, 40.0);
        assert!(box_r.contains(10.0, 20.0));
        assert!(box_r.contains(50.0, 35.0));
        assert!(!box_r.contains(9.9, 20.0));
        assert!(!box_r.contains(110.0, 20.0));
        assert!(!box_r.contains(10.0, 60.0));
        let d = box_r.d2d();
        assert_eq!((d.left, d.top, d.right, d.bottom), (10.0, 20.0, 110.0, 60.0));
    }

    #[test]
    fn easing_and_shake_bounds() {
        assert_eq!(out_cubic(-1.0), 0.0);
        assert_eq!(out_cubic(0.0), 0.0);
        assert!((out_cubic(0.5) - 0.875).abs() < 1e-5);
        assert_eq!(out_cubic(1.0), 1.0);
        assert_eq!(out_cubic(2.0), 1.0);

        assert_eq!(shake_offset(None), 0.0);
        let expired = Instant::now() - Duration::from_millis(SHAKE_MS as u64 + 50);
        assert_eq!(shake_offset(Some(expired)), 0.0);
        let active = Instant::now() - Duration::from_millis(30);
        assert!(shake_offset(Some(active)).abs() <= 6.0);
    }

    #[test]
    fn segment_slot_mirrors_only_when_rtl_and_not_ltr() {
        assert_eq!(segment_slot(0, 2, false, false), 0.0);
        assert_eq!(segment_slot(1, 2, false, false), 1.0);
        assert_eq!(segment_slot(0, 2, true, false), 1.0);
        assert_eq!(segment_slot(1, 2, true, false), 0.0);
        // Language switch keeps LTR order even in Arabic UI.
        assert_eq!(segment_slot(0, 2, true, true), 0.0);
        assert_eq!(segment_slot(1, 2, true, true), 1.0);
    }

    #[test]
    fn color_conversions_and_mixing() {
        let c = color(0x6366f1);
        assert!((c.r - 0x63 as f32 / 255.0).abs() < 1e-5);
        assert!((c.g - 0x66 as f32 / 255.0).abs() < 1e-5);
        assert!((c.b - 0xf1 as f32 / 255.0).abs() < 1e-5);
        assert_eq!(c.a, 1.0);

        // RGB -> BGR COLORREF
        assert_eq!(colorref(0x112233), COLORREF(0x332211));
        assert_eq!(mix(0x000000, 0xffffff, 0.0), 0x000000);
        assert_eq!(mix(0x000000, 0xffffff, 1.0), 0xffffff);
        assert_eq!(mix(0x000000, 0xfe8040, 0.5), 0x7f4020);
    }
}
