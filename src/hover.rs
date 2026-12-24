// The Hover Card: a non-focus-stealing D2D popup shown on tray icon hover (NIN_POPUPOPEN).
// Displays a large smoothly depleting progress ring, remaining time, timer name, and end clock time.
// Falls back to the standard Windows text tooltip if creation fails.
use crate::{
    card::{self, ACCENT},
    core::{State, wall_now},
    i18n::{self, LRM, finished_ago_text, minutes_text, t, tf},
    icon,
};
use std::{
    cell::{Cell, RefCell},
    f32::consts::TAU,
    time::Instant,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dwm::*,
            Gdi::*,
        },
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime},
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::*,
        },
    },
    core::{Result, w},
};

const W: f32 = 228.0;
const H: f32 = 198.0;
const FRAME_TIMER: usize = 1;
const ELAPSED_TIMER: usize = 2;
const OPEN_MS: f32 = 150.0;
const CLOSE_MS: f32 = 110.0;
const WM_HOVER_DESTROY: u32 = WM_APP + 30;

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub state: State,
    pub remaining: f64,
    pub total: f64,
    pub name: String,
    pub finished_at: Option<f64>,
    pub default_minutes: i64,
}

#[derive(Clone, Copy)]
struct Palette {
    card: u32,
    text: u32,
    muted: u32,
    line: u32,
}

const LIGHT: Palette = Palette { card: 0xffffff, text: 0x1f2330, muted: 0x6b7280, line: 0xe5e7f0 };
const DARK: Palette = Palette { card: 0x23252f, text: 0xeceef6, muted: 0x9aa0b4, line: 0x363948 };

struct HoverState {
    hwnd: HWND,
    dpi: u32,
    rtl: bool,
    palette: Palette,
    rt: Option<ID2D1HwndRenderTarget>,
    d2d: Option<ID2D1Factory>,
    write: Option<IDWriteFactory>,
    anim_start: Instant,
    animating: bool,
    closing: bool,
    origin_y: i32,
    slide_dir: f32, // +1 slides up into place, -1 slides down into place
}

thread_local! {
    static OPEN: Cell<Option<HWND>> = const { Cell::new(None) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static STATE: RefCell<Option<HoverState>> = const { RefCell::new(None) };
}

fn out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn color(c: u32, a: f32) -> D2D1_COLOR_F {
    let ch = |s: u32| ((c >> s) & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: ch(16), g: ch(8), b: ch(0), a }
}

macro_rules! pt {
    ($x:expr, $y:expr) => {{
        let mut p = D2D1_ELLIPSE::default().point;
        p.x = $x;
        p.y = $y;
        p
    }};
}

fn now_local_seconds() -> u32 {
    let st = unsafe { GetLocalTime() };
    (st.wHour as u32 * 60 + st.wMinute as u32) * 60 + st.wSecond as u32
}

/// Formats "Ends 14:30" (or "Ends tomorrow 00:15" when ending tomorrow, matching New Timer).
pub fn format_ends_at(now_secs: u32, remaining_secs: f64) -> String {
    let add = remaining_secs.max(0.0).ceil() as u64;
    let total = now_secs as u64 + add;
    let days = total / 86_400;
    let day_secs = (total % 86_400) as u32;
    let hm = format!("{LRM}{:02}:{:02}", day_secs / 3600, (day_secs % 3600) / 60);
    if days == 1 {
        tf("hover_ends_tomorrow", &[("time", &hm)])
    } else {
        tf("hover_ends", &[("time", &hm)])
    }
}

/// Computes the hover card top-left (x, y) and slide direction (+1 from bottom, -1 from top)
/// relative to the tray icon rect and monitor work area (supports top, bottom, left, right taskbars).
pub fn place_near(anchor: RECT, work: RECT, mon: RECT, w: i32, h: i32, gap: i32) -> (i32, i32, f32) {
    let cx = (anchor.left + anchor.right) / 2;
    let cy = (anchor.top + anchor.bottom) / 2;
    let (raw_x, raw_y, slide_dir) = if work.top > mon.top && cy <= work.top + 8 {
        // Top taskbar
        (cx - w / 2, anchor.bottom.max(work.top) + gap, -1.0)
    } else if work.bottom < mon.bottom && cy >= work.bottom - 8 {
        // Bottom taskbar (standard)
        (cx - w / 2, anchor.top.min(work.bottom) - h - gap, 1.0)
    } else if work.left > mon.left && cx <= work.left + 8 {
        // Left taskbar
        (anchor.right.max(work.left) + gap, cy - h / 2, 1.0)
    } else if work.right < mon.right && cx >= work.right - 8 {
        // Right taskbar
        (anchor.left.min(work.right) - w - gap, cy - h / 2, 1.0)
    } else if cy > (mon.top + mon.bottom) / 2 {
        (cx - w / 2, anchor.top - h - gap, 1.0)
    } else {
        (cx - w / 2, anchor.bottom + gap, -1.0)
    };
    let min_x = work.left + gap;
    let max_x = (work.right - w - gap).max(min_x);
    let min_y = work.top + gap;
    let max_y = (work.bottom - h - gap).max(min_y);
    (raw_x.clamp(min_x, max_x), raw_y.clamp(min_y, max_y), slide_dir)
}

fn open_hwnd() -> Option<HWND> {
    OPEN.get().filter(|h| unsafe { IsWindow(Some(*h)) }.as_bool())
}

/// Opens (or refreshes) the hover card anchored near the tray icon.
/// Returns false if window creation failed so the caller can fall back to the standard tooltip.
pub fn open(anchor_rect: Option<RECT>, fallback_pt: POINT) -> bool {
    let anchor = anchor_rect.unwrap_or(RECT {
        left: fallback_pt.x - 12,
        top: fallback_pt.y - 12,
        right: fallback_pt.x + 12,
        bottom: fallback_pt.y + 12,
    });

    if let Some(h) = open_hwnd() {
        // Destroy any stale or closing hover window so the reopened one picks up fresh anchor, DPI, theme, and RTL.
        let _ = unsafe { DestroyWindow(h) };
    }

    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return false };
        let class = w!("TickTrayHover");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let monitor = MonitorFromRect(&anchor, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut other) = (96u32, 96u32);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut other);
        let dpi = dpi.max(96);
        let scale = dpi as f32 / 96.0;
        let w = (W * scale).round() as i32;
        let h = (H * scale).round() as i32;
        let gap = (10.0 * scale).round() as i32;
        let (x, y, slide_dir) = place_near(anchor, info.rcWork, info.rcMonitor, w, h, gap);

        let ex = WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let Ok(hwnd) = CreateWindowExW(
            ex,
            class,
            w!("TickTray"),
            WS_POPUP,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            crate::log::warning("hover card window creation failed; falling back to text tooltip");
            return false;
        };

        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA);
        let corner = DWMWCP_ROUND.0 as u32;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const corner).cast(), 4);
        let dark = card::is_dark();
        let dark_mode: u32 = dark.into();
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark_mode).cast(), 4);

        let d2d = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok();
        let write = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok();
        if d2d.is_none() || write.is_none() {
            let _ = DestroyWindow(hwnd);
            crate::log::warning("hover card D2D factory failed; falling back to text tooltip");
            return false;
        }

        let mut st = HoverState {
            hwnd,
            dpi,
            rtl: i18n::is_rtl(),
            palette: if dark { DARK } else { LIGHT },
            rt: None,
            d2d,
            write,
            anim_start: Instant::now(),
            animating: true,
            closing: false,
            origin_y: y,
            slide_dir,
        };
        st.step_anim();
        st.sync_timers();
        STATE.replace(Some(st));
        OPEN.set(Some(hwnd));
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = InvalidateRect(Some(hwnd), None, false);
        true
    }
}

/// Closes the hover card smoothly if currently open.
pub fn close() {
    if open_hwnd().is_none() {
        return;
    }
    STATE.with_borrow_mut(|slot| {
        if let Some(st) = slot.as_mut()
            && !st.closing
        {
            st.closing = true;
            st.animating = true;
            st.anim_start = Instant::now();
            unsafe {
                let _ = KillTimer(Some(st.hwnd), ELAPSED_TIMER);
                SetTimer(Some(st.hwnd), FRAME_TIMER, 16, None);
            }
        }
    });
}

/// Immediately destroys the hover card (app exit).
pub fn close_now() {
    if let Some(h) = open_hwnd() {
        let _ = unsafe { DestroyWindow(h) };
    }
}

/// Triggers a repaint and timer update when the timer state changes while hovered.
pub fn refresh_if_open() {
    if open_hwnd().is_none() {
        return;
    }
    STATE.with_borrow_mut(|slot| {
        if let Some(st) = slot.as_mut()
            && !st.closing
        {
            st.sync_timers();
            st.invalidate();
        }
    });
}

impl HoverState {
    fn px(&self, v: f32) -> i32 {
        (v * self.dpi as f32 / 96.0).round() as i32
    }

    fn invalidate(&self) {
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    /// Runs the 33ms smooth-ring timer ONLY while visible and Running; 15s timer while Finished;
    /// zero timers while Idle or Paused once open animation settles.
    fn sync_timers(&self) {
        let state = crate::hover_snapshot().map(|s| s.state).unwrap_or(State::Idle);
        unsafe {
            if self.animating {
                SetTimer(Some(self.hwnd), FRAME_TIMER, 16, None);
            } else if state == State::Running {
                SetTimer(Some(self.hwnd), FRAME_TIMER, 33, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), FRAME_TIMER);
            }
            if state == State::Finished && !self.closing {
                SetTimer(Some(self.hwnd), ELAPSED_TIMER, 15_000, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), ELAPSED_TIMER);
            }
        }
    }

    fn step_anim(&mut self) -> bool {
        if !self.animating {
            return false;
        }
        let ms = self.anim_start.elapsed().as_secs_f32() * 1000.0;
        let (p, alpha, dy) = if self.closing {
            let p = (ms / CLOSE_MS).clamp(0.0, 1.0);
            let e = out_cubic(p);
            (p, 1.0 - e, 6.0 * e * self.slide_dir)
        } else {
            let p = (ms / OPEN_MS).clamp(0.0, 1.0);
            let e = out_cubic(p);
            (p, e, 8.0 * (1.0 - e) * self.slide_dir)
        };
        unsafe {
            let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), (alpha * 255.0).round() as u8, LWA_ALPHA);
            let mut wr = RECT::default();
            let _ = GetWindowRect(self.hwnd, &mut wr);
            let _ = SetWindowPos(self.hwnd, None, wr.left, self.origin_y + self.px(dy), 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        if p >= 1.0 {
            self.animating = false;
            if self.closing {
                let _ = unsafe { PostMessageW(Some(self.hwnd), WM_HOVER_DESTROY, WPARAM(0), LPARAM(0)) };
            } else {
                self.sync_timers();
            }
            return false;
        }
        true
    }

    fn draw_text(
        &self,
        rt: &ID2D1HwndRenderTarget,
        write: &IDWriteFactory,
        text: &str,
        rect: D2D_RECT_F,
        size: f32,
        bold: bool,
        ink: u32,
        rtl: bool,
    ) -> Result<()> {
        unsafe {
            let weight = if bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_REGULAR };
            let locale = if rtl { w!("ar-sa") } else { w!("en-us") };
            let fmt = write.CreateTextFormat(w!("Segoe UI"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, locale)?;
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let sign = write.CreateEllipsisTrimmingSign(&fmt)?;
            let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
            fmt.SetTrimming(&trim, &sign)?;
            if rtl {
                fmt.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
            }
            let wide: Vec<u16> = text.encode_utf16().collect();
            let layout = write.CreateTextLayout(&wide, &fmt, (rect.right - rect.left).max(1.0), (rect.bottom - rect.top).max(1.0))?;
            let brush = rt.CreateSolidColorBrush(&color(ink, 1.0), None)?;
            rt.DrawTextLayout(pt!(rect.left, rect.top), &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
            Ok(())
        }
    }

    fn paint(&mut self) -> Result<()> {
        let Some(d2d) = self.d2d.clone() else { return Ok(()) };
        let Some(write) = self.write.clone() else { return Ok(()) };
        if self.rt.is_none() {
            let mut rc = RECT::default();
            unsafe { GetClientRect(self.hwnd, &mut rc)? };
            let props = D2D1_RENDER_TARGET_PROPERTIES { dpiX: self.dpi as f32, dpiY: self.dpi as f32, ..Default::default() };
            let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: self.hwnd,
                pixelSize: D2D_SIZE_U { width: rc.right.max(1) as u32, height: rc.bottom.max(1) as u32 },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            self.rt = Some(unsafe { d2d.CreateHwndRenderTarget(&props, &hwnd_props)? });
        }
        let rt = self.rt.clone().unwrap();
        let snap = crate::hover_snapshot().unwrap_or(Snapshot {
            state: State::Idle,
            remaining: 0.0,
            total: 0.0,
            name: String::new(),
            finished_at: None,
            default_minutes: 20,
        });
        let p = self.palette;

        unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&color(p.card, 1.0)));

            // Subtle outer border matching card.rs theme line.
            let border_brush = rt.CreateSolidColorBrush(&color(p.line, 1.0), None)?;
            rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: 0.5, top: 0.5, right: W - 0.5, bottom: H - 0.5 },
                    radiusX: 8.0,
                    radiusY: 8.0,
                },
                &border_brush,
                1.0,
                None,
            );

            // Large progress ring centered in upper area.
            let cx = W / 2.0;
            let cy = 72.0;
            let r = 48.0;
            let sw = 6.5;
            let track_brush = rt.CreateSolidColorBrush(&color(p.line, 1.0), None)?;
            let ring = D2D1_ELLIPSE { point: pt!(cx, cy), radiusX: r, radiusY: r };
            rt.DrawEllipse(&ring, &track_brush, sw, None);

            let is_last_min = snap.state == State::Running && snap.remaining > 0.0 && (snap.remaining.ceil() as i64) <= 59;
            let fraction = match snap.state {
                State::Running | State::Paused => {
                    if snap.total > 0.0 {
                        (snap.remaining / snap.total).clamp(0.0, 1.0) as f32
                    } else {
                        0.0
                    }
                }
                State::Finished => 1.0,
                State::Idle => 0.75,
            };

            let stops = match snap.state {
                State::Paused => [
                    D2D1_GRADIENT_STOP { position: 0.0, color: color(0x646b8a, 1.0) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: color(0x4e5472, 1.0) },
                ],
                State::Running if is_last_min => [
                    D2D1_GRADIENT_STOP { position: 0.0, color: color(0xf59e0b, 1.0) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: color(0xd97706, 1.0) },
                ],
                _ => [
                    D2D1_GRADIENT_STOP { position: 0.0, color: color(ACCENT, 1.0) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: color(0x8b3dd6, 1.0) },
                ],
            };
            let stop_col = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let arc_brush = rt.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: pt!(cx - r, cy - r), endPoint: pt!(cx + r, cy + r) },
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

            if fraction >= 0.999 {
                rt.DrawEllipse(&ring, &arc_brush, sw, None);
            } else if fraction > 0.002 {
                let angle = fraction * TAU;
                let path = d2d.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(pt!(cx, cy - r), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: pt!(cx + r * angle.sin(), cy - r * angle.cos()),
                    size: D2D_SIZE_F { width: r, height: r },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: if fraction > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                rt.DrawGeometry(&path, &arc_brush, sw, &round);
            }

            // Center content inside the ring.
            match snap.state {
                State::Running => {
                    let time_str = icon::format_time(snap.remaining);
                    let font_size = if time_str.len() > 5 { 17.5 } else { 22.0 };
                    let time_ink = if is_last_min { 0xd97706 } else { p.text };
                    self.draw_text(
                        &rt,
                        &write,
                        &time_str,
                        D2D_RECT_F { left: cx - 42.0, top: cy - 18.0, right: cx + 42.0, bottom: cy + 18.0 },
                        font_size,
                        true,
                        time_ink,
                        false,
                    )?;
                }
                State::Paused => {
                    // Calm pause symbol above remaining time inside the ring.
                    let pause_brush = rt.CreateSolidColorBrush(&color(0x646b8a, 1.0), None)?;
                    let bw = 4.0;
                    let bh = 13.0;
                    let bgap = 4.0;
                    let py = cy - 22.0;
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: cx - bgap / 2.0 - bw, top: py, right: cx - bgap / 2.0, bottom: py + bh },
                            radiusX: 1.5,
                            radiusY: 1.5,
                        },
                        &pause_brush,
                    );
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: cx + bgap / 2.0, top: py, right: cx + bgap / 2.0 + bw, bottom: py + bh },
                            radiusX: 1.5,
                            radiusY: 1.5,
                        },
                        &pause_brush,
                    );
                    let time_str = icon::format_time(snap.remaining);
                    let font_size = if time_str.len() > 5 { 15.0 } else { 18.0 };
                    self.draw_text(
                        &rt,
                        &write,
                        &time_str,
                        D2D_RECT_F { left: cx - 42.0, top: cy - 2.0, right: cx + 42.0, bottom: cy + 24.0 },
                        font_size,
                        true,
                        p.muted,
                        false,
                    )?;
                }
                State::Finished | State::Idle => {
                    let path = d2d.CreatePathGeometry()?;
                    let sink = path.Open()?;
                    sink.BeginFigure(pt!(cx - 16.0, cy + 1.0), D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddLine(pt!(cx - 4.0, cy + 13.0));
                    sink.AddLine(pt!(cx + 18.0, cy - 12.0));
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    sink.Close()?;
                    rt.DrawGeometry(&path, &arc_brush, 5.5, &round);
                }
            }

            // Bottom text rows (name / status + ends at / elapsed / hint).
            let pad = 16.0;
            let row1 = D2D_RECT_F { left: pad, top: 134.0, right: W - pad, bottom: 156.0 };
            let row2 = D2D_RECT_F { left: pad, top: 158.0, right: W - pad, bottom: 178.0 };
            match snap.state {
                State::Running => {
                    let ends = format_ends_at(now_local_seconds(), snap.remaining);
                    if snap.name.is_empty() {
                        let single = D2D_RECT_F { left: pad, top: 144.0, right: W - pad, bottom: 168.0 };
                        self.draw_text(&rt, &write, &ends, single, 13.0, false, p.muted, self.rtl)?;
                    } else {
                        self.draw_text(&rt, &write, &snap.name, row1, 13.5, true, p.text, self.rtl)?;
                        self.draw_text(&rt, &write, &ends, row2, 12.0, false, p.muted, self.rtl)?;
                    }
                }
                State::Paused => {
                    if snap.name.is_empty() {
                        let single = D2D_RECT_F { left: pad, top: 144.0, right: W - pad, bottom: 168.0 };
                        self.draw_text(&rt, &write, t("hover_paused"), single, 13.0, false, p.muted, self.rtl)?;
                    } else {
                        self.draw_text(&rt, &write, &snap.name, row1, 13.5, true, p.text, self.rtl)?;
                        self.draw_text(&rt, &write, t("hover_paused"), row2, 12.0, false, p.muted, self.rtl)?;
                    }
                }
                State::Finished => {
                    let title = if snap.name.is_empty() { t("done") } else { snap.name.as_str() };
                    let elapsed = snap.finished_at.map_or(0.0, |f| (wall_now() - f).max(0.0));
                    let sub = finished_ago_text(elapsed);
                    self.draw_text(&rt, &write, title, row1, 13.5, true, p.text, self.rtl)?;
                    self.draw_text(&rt, &write, &sub, row2, 12.0, false, p.muted, self.rtl)?;
                }
                State::Idle => {
                    let hint = tf("hover_idle_hint", &[("mm", &minutes_text(snap.default_minutes))]);
                    self.draw_text(&rt, &write, t("hover_idle"), row1, 13.5, true, p.text, self.rtl)?;
                    self.draw_text(&rt, &write, &hint, row2, 11.5, false, p.muted, self.rtl)?;
                }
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
}

fn with_hover<T>(f: impl FnOnce(&mut HoverState) -> T) -> Option<T> {
    if BUSY.replace(true) {
        return None;
    }
    let out = STATE.with_borrow_mut(|slot| slot.as_mut().map(f));
    BUSY.set(false);
    out
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            with_hover(|st| {
                let mut ps = PAINTSTRUCT::default();
                unsafe { BeginPaint(hwnd, &mut ps) };
                if let Err(e) = st.paint() {
                    crate::log::error(&format!("hover paint failed: {e}"));
                }
                let _ = unsafe { EndPaint(hwnd, &ps) };
            });
            LRESULT(0)
        }
        WM_TIMER if wp.0 == FRAME_TIMER => {
            with_hover(|st| {
                st.step_anim();
                st.invalidate();
            });
            LRESULT(0)
        }
        WM_TIMER if wp.0 == ELAPSED_TIMER => {
            with_hover(|st| st.invalidate());
            LRESULT(0)
        }
        WM_HOVER_DESTROY => {
            let should_destroy = STATE.with_borrow(|slot| slot.as_ref().is_none_or(|st| st.closing));
            if should_destroy {
                let _ = unsafe { DestroyWindow(hwnd) };
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            with_hover(|st| {
                st.dpi = ((wp.0 & 0xFFFF) as u32).max(96);
                let rc = unsafe { &*(lp.0 as *const RECT) };
                let monitor = unsafe { MonitorFromRect(rc, MONITOR_DEFAULTTONEAREST) };
                let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = unsafe { GetMonitorInfoW(monitor, &mut info) };
                let work = info.rcWork;
                let scale = st.dpi as f32 / 96.0;
                let w = (W * scale).round() as i32;
                let h = (H * scale).round() as i32;
                let x = rc.left.clamp(work.left, (work.right - w).max(work.left));
                let y = rc.top.clamp(work.top, (work.bottom - h).max(work.top));
                let _ = unsafe { SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE) };
                st.origin_y = y;
                st.rt = None;
                st.invalidate();
            });
            LRESULT(0)
        }
        WM_NCDESTROY => {
            if OPEN.get() == Some(hwnd) {
                OPEN.set(None);
            }
            STATE.replace(None);
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ends_at_handles_today_and_tomorrow() {
        let _guard = i18n::LANG_LOCK.lock().unwrap();
        i18n::set_language("ar");
        assert_eq!(format_ends_at(14 * 3600 + 5 * 60, 25.0 * 60.0), format!("ينتهي {LRM}14:30"));
        assert_eq!(format_ends_at(23 * 3600 + 50 * 60, 25.0 * 60.0), format!("ينتهي غدًا {LRM}00:15"));
        assert_eq!(format_ends_at(14 * 3600, 48.0 * 3600.0), format!("ينتهي {LRM}14:00"));
        i18n::set_language("en");
        assert_eq!(format_ends_at(14 * 3600 + 5 * 60, 25.0 * 60.0), format!("Ends {LRM}14:30"));
        assert_eq!(format_ends_at(23 * 3600 + 50 * 60, 25.0 * 60.0), format!("Ends tomorrow {LRM}00:15"));
        assert_eq!(format_ends_at(14 * 3600, 48.0 * 3600.0), format!("Ends {LRM}14:00"));
    }

    #[test]
    fn places_above_bottom_taskbar_and_below_top_taskbar() {
        let mon = RECT { left: 0, top: 0, right: 1280, bottom: 800 };
        // Top taskbar (height 58)
        let work_top = RECT { left: 0, top: 58, right: 1280, bottom: 800 };
        let anchor_top = RECT { left: 1100, top: 10, right: 1124, bottom: 48 };
        let (x, y, dir) = place_near(anchor_top, work_top, mon, 228, 198, 10);
        assert!(y >= 68, "should sit below top taskbar, got y={y}");
        assert!(x + 228 <= 1270);
        assert_eq!(dir, -1.0);

        // Bottom taskbar (height 48)
        let work_bot = RECT { left: 0, top: 0, right: 1280, bottom: 752 };
        let anchor_bot = RECT { left: 1100, top: 760, right: 1124, bottom: 792 };
        let (x2, y2, dir2) = place_near(anchor_bot, work_bot, mon, 228, 198, 10);
        assert!(y2 + 198 <= 742, "should sit above bottom taskbar, got y2={y2}");
        assert!(x2 + 228 <= 1270);
        assert_eq!(dir2, 1.0);
    }
}
