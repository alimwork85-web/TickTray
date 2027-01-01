// The tray menu: a real Windows menu (keys, screen readers) painted with Direct2D in the
// settings window's colors, light or dark, right-to-left in Arabic. Adapted from Madar's tray/look.rs.
// Should painting fail, Windows draws the plain menu.
use std::cell::RefCell;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dwm::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::*,
        },
        System::{
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
            Threading::GetCurrentThreadId,
        },
        UI::{
            Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_DISABLED, ODS_GRAYED, ODS_SELECTED, ODT_MENU},
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Shell::{DefSubclassProc, GetWindowSubclass, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, Result, w},
};

// Command ids.
pub const START_DEFAULT: u32 = 1;
pub const CUSTOM: u32 = 2;
pub const UNTIL: u32 = 3;
pub const PAUSE_RESUME: u32 = 4;
pub const EXTEND: u32 = 5;
pub const SNOOZE: u32 = 6;
pub const CANCEL: u32 = 7;
pub const SETTINGS: u32 = 8;
pub const QUIT: u32 = 9;
pub const POMODORO: u32 = 10;
pub const POMODORO_NEXT: u32 = 11;
/// QUICK + index into core::QUICK_MINUTES.
pub const QUICK: u32 = 100;
/// RECENT + index into config.recent_timers.
pub const RECENT: u32 = 200;

const SEPARATOR: usize = usize::MAX;

/// One row as built by the caller.
pub enum Entry {
    Item { id: u32, text: String, glyph: char, enabled: bool },
    Sub { text: String, glyph: char, items: Vec<Entry> },
    Separator,
}

// At 96 DPI.
const HEIGHT: f32 = 34.0;
const LINE: f32 = 9.0;
const SIDE: f32 = 4.0;
const ICON: f32 = 22.0;
const TEXT: f32 = 44.0;
const END: f32 = 34.0; // room for the submenu chevron
const SUBCLASS: usize = 1;

#[derive(Clone, Copy)]
struct Palette {
    plate: u32,
    text: u32,
    muted: u32,
    line: u32,
    hover: u32,
}

// Same colors as settings_dialog.py.
const LIGHT: Palette = Palette { plate: 0xffffff, text: 0x1f2330, muted: 0x9ca0ae, line: 0xe5e7f0, hover: 0xe6e8f6 };
const DARK: Palette = Palette { plate: 0x23252f, text: 0xeceef6, muted: 0x6c7186, line: 0x363948, hover: 0x3a3d4d };

/// The taskbar's mode, which its menus follow.
pub fn system_is_dark() -> bool {
    let mut value = 1u32;
    let mut size = size_of::<u32>() as u32;
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    found.is_ok() && value == 0
}

struct Row {
    text: String,
    glyph: char,
    sub: bool,
}

struct Look {
    p: Palette,
    dpi: u32,
    rtl: bool,
    rows: Vec<Row>,
    back: HBRUSH,
    rt: ID2D1DCRenderTarget,
    write: IDWriteFactory,
    icon: IDWriteTextFormat,
    text: IDWriteTextFormat,
}

impl Drop for Look {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(self.back.into()) };
    }
}

thread_local! {
    static LOOK: RefCell<Option<Look>> = const { RefCell::new(None) };
}

fn color(c: u32) -> D2D1_COLOR_F {
    let ch = |s: u32| ((c >> s) & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: ch(16), g: ch(8), b: ch(0), a: 1.0 }
}

fn rgb(c: u32) -> COLORREF {
    COLORREF((c & 255) << 16 | c & 0xFF00 | c >> 16 & 255)
}

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F { left, top, right, bottom }
}

impl Look {
    fn new(p: Palette, dpi: u32, rtl: bool) -> Result<Self> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE },
                dpiX: dpi as f32,
                dpiY: dpi as f32,
                ..Default::default()
            };
            let format = |family, size, locale| -> Result<IDWriteTextFormat> {
                let f = write.CreateTextFormat(
                    family,
                    None,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    locale,
                )?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                Ok(f)
            };
            let icon = format(w!("Segoe Fluent Icons"), 16.0, w!("en-us"))?;
            icon.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let text = format(w!("Segoe UI Variable Text"), 14.0, if rtl { w!("ar-sa") } else { w!("en-us") })?;
            let sign = write.CreateEllipsisTrimmingSign(&text)?;
            let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
            text.SetTrimming(&trim, &sign)?;
            if rtl {
                text.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
            }
            Ok(Self {
                rt: d2d.CreateDCRenderTarget(&props)?,
                text,
                icon,
                write,
                back: CreateSolidBrush(rgb(p.plate)),
                rows: Vec::new(),
                p,
                dpi,
                rtl,
            })
        }
    }

    fn px(&self, v: f32) -> u32 {
        (v * self.dpi as f32 / 96.0).round() as u32
    }

    fn layout(&self, text: &str, width: f32, height: f32) -> Result<IDWriteTextLayout> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe { self.write.CreateTextLayout(&wide, &self.text, width.max(1.0), height) }
    }

    fn text_width(&self, text: &str) -> f32 {
        let mut m = DWRITE_TEXT_METRICS::default();
        match self.layout(text, 2000.0, HEIGHT).and_then(|l| unsafe { l.GetMetrics(&mut m) }) {
            Ok(()) => m.widthIncludingTrailingWhitespace,
            Err(_) => 160.0,
        }
    }

    fn item(&self, d: &DRAWITEMSTRUCT) -> Result<()> {
        let p = self.p;
        let dip = |v: i32| v as f32 * 96.0 / self.dpi as f32;
        let (w, h) = (dip(d.rcItem.right - d.rcItem.left), dip(d.rcItem.bottom - d.rcItem.top));
        let off = d.itemState.0 & (ODS_GRAYED.0 | ODS_DISABLED.0) != 0;
        let chosen = !off && d.itemState.0 & ODS_SELECTED.0 != 0;
        let ink = if off { p.muted } else { p.text };
        // Mirror an x position (from the start edge) in right-to-left.
        let x = |v: f32| if self.rtl { w - v } else { v };
        let rt = &self.rt;
        unsafe {
            // A right-to-left menu mirrors its DC; keep our bitmap the right way round (we lay out RTL ourselves).
            if GetLayout(d.hDC) & LAYOUT_RTL.0 != 0 {
                SetLayout(d.hDC, LAYOUT_RTL | LAYOUT_BITMAPORIENTATIONPRESERVED);
            }
            rt.BindDC(d.hDC, &d.rcItem)?;
            let brush = |c| rt.CreateSolidColorBrush(&color(c), None);
            let ink_brush = brush(ink)?;
            rt.BeginDraw();
            rt.Clear(Some(&color(p.plate)));
            if d.itemData == SEPARATOR {
                rt.FillRectangle(&rect(SIDE + 8.0, h / 2.0 - 0.5, w - SIDE - 8.0, h / 2.0 + 0.5), &brush(p.line)?);
                return rt.EndDraw(None, None);
            }
            if chosen {
                let pill = D2D1_ROUNDED_RECT { rect: rect(SIDE, 1.0, w - SIDE, h - 1.0), radiusX: 5.0, radiusY: 5.0 };
                rt.FillRoundedRectangle(&pill, &brush(p.hover)?);
            }
            let Some(row) = self.rows.get(d.itemData) else { return rt.EndDraw(None, None) };
            let glyph = |center: f32, g: char| {
                let mut buf = [0u16; 2];
                rt.DrawText(
                    g.encode_utf16(&mut buf),
                    &self.icon,
                    &rect(center - 12.0, 0.0, center + 12.0, h),
                    &ink_brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            };
            if row.glyph != ' ' {
                glyph(x(ICON), row.glyph);
            }
            if row.sub {
                glyph(x(w - 20.0), if self.rtl { '\u{E76B}' } else { '\u{E76C}' });
            }
            let line = self.layout(&row.text, w - TEXT - END, h)?;
            let mut origin = D2D1_ELLIPSE::default().point;
            origin.x = if self.rtl { END } else { TEXT };
            rt.DrawTextLayout(origin, &line, &ink_brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
            rt.EndDraw(None, None)
        }
    }
}

/// Builds the menu, shows it at `at` and returns the chosen command (0 when dismissed).
pub fn show(owner: HWND, at: POINT, entries: Vec<Entry>, rtl: bool) -> u32 {
    let mut dpi = (96, 0);
    unsafe {
        let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi.0, &mut dpi.1);
    }
    let look = Look::new(if system_is_dark() { DARK } else { LIGHT }, dpi.0, rtl).ok();
    let painted = look.is_some();
    LOOK.replace(look);

    let mut rows = Vec::new();
    let Ok(menu) = build(&entries, rtl, painted, &mut rows) else {
        LOOK.replace(None);
        return 0;
    };
    LOOK.with_borrow_mut(|l| {
        if let Some(l) = l {
            l.rows = rows;
            let info = MENUINFO {
                cbSize: size_of::<MENUINFO>() as u32,
                fMask: MIM_BACKGROUND | MIM_APPLYTOSUBMENUS,
                hbrBack: l.back,
                ..Default::default()
            };
            let _ = unsafe { SetMenuInfo(menu, &info) };
        }
    });

    // In Arabic the whole menu is right-to-left: it opens leftwards and so do its submenus.
    let align = if rtl { TPM_RIGHTALIGN | TPM_LAYOUTRTL } else { TPM_LEFTALIGN };
    let chosen = unsafe {
        let _ = SetForegroundWindow(owner);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | align, at.x, at.y, None, owner, None);
        let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        cmd.0 as u32
    };
    LOOK.replace(None);
    chosen
}

fn build(entries: &[Entry], rtl: bool, painted: bool, rows: &mut Vec<Row>) -> Result<HMENU> {
    let menu = unsafe { CreatePopupMenu()? };
    for (index, entry) in entries.iter().enumerate() {
        let (flags, id, text, data) = match entry {
            Entry::Separator => (MF_SEPARATOR, 0usize, String::new(), SEPARATOR),
            Entry::Item { id, text, glyph, enabled } => {
                rows.push(Row { text: text.clone(), glyph: *glyph, sub: false });
                let grey = if *enabled { MF_ENABLED } else { MF_GRAYED };
                (MF_STRING | grey, *id as usize, text.clone(), rows.len() - 1)
            }
            Entry::Sub { text, glyph, items } => {
                rows.push(Row { text: text.clone(), glyph: *glyph, sub: true });
                let data = rows.len() - 1;
                let sub = build(items, rtl, painted, rows)?;
                (MF_STRING | MF_POPUP, sub.0 as usize, text.clone(), data)
            }
        };
        let label = HSTRING::from(text);
        unsafe { AppendMenuW(menu, flags, id, &label)? };
        if painted || rtl {
            own(menu, index as u32, data, painted, rtl)?;
        }
    }
    Ok(menu)
}

/// Marks an item to be drawn here; its text stays for screen readers.
fn own(m: HMENU, index: u32, data: usize, painted: bool, rtl: bool) -> Result<()> {
    let mut info = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE, ..Default::default() };
    unsafe {
        GetMenuItemInfoW(m, index, true, &mut info)?;
        info.fMask |= MIIM_DATA;
        if painted {
            info.fType |= MFT_OWNERDRAW;
        }
        if rtl {
            info.fType |= MFT_RIGHTORDER; // submenus open to the left
        }
        info.dwItemData = data;
        SetMenuItemInfoW(m, index, true, &info)
    }
}

/// The messages with which Windows asks the menu's owner to draw it.
pub fn handle(msg: u32, l: LPARAM) -> Option<LRESULT> {
    if !matches!(msg, WM_MEASUREITEM | WM_DRAWITEM) {
        return None;
    }
    LOOK.with_borrow(|look| {
        let look = look.as_ref()?;
        if msg == WM_MEASUREITEM {
            let m = unsafe { &mut *(l.0 as *mut MEASUREITEMSTRUCT) };
            if m.CtlType != ODT_MENU {
                return None;
            }
            let line = m.itemData == SEPARATOR;
            let width = look.rows.get(m.itemData).map_or(0.0, |r| look.text_width(&r.text));
            m.itemWidth = look.px((TEXT + width + END).clamp(180.0, 300.0));
            m.itemHeight = look.px(if line { LINE } else { HEIGHT });
            return Some(LRESULT(1));
        }
        let d = unsafe { &*(l.0 as *const DRAWITEMSTRUCT) };
        if d.CtlType != ODT_MENU {
            return None;
        }
        dress(look);
        let _ = look.item(d);
        let r = d.rcItem;
        // Else Windows draws its own arrow over ours.
        unsafe { ExcludeClipRect(d.hDC, r.left, r.top, r.right, r.bottom) };
        Some(LRESULT(1))
    })
}

/// Gives every menu window of ours that has none yet a round corner and an edge in the menu's color.
fn dress(look: &Look) {
    let mut after = None;
    while let Ok(h) = unsafe { FindWindowExW(None, after, w!("#32768"), None) } {
        after = Some(h);
        unsafe {
            if GetWindowThreadProcessId(h, None) != GetCurrentThreadId()
                || GetWindowSubclass(h, Some(edge_proc), SUBCLASS, None).as_bool()
                || !SetWindowSubclass(h, Some(edge_proc), SUBCLASS, 0).as_bool()
            {
                continue;
            }
            let set = |what: DWMWINDOWATTRIBUTE, value: u32| {
                let _ = DwmSetWindowAttribute(h, what, (&raw const value).cast(), size_of::<u32>() as u32);
            };
            set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0 as u32);
            set(DWMWA_BORDER_COLOR, rgb(look.p.line).0);
            let _ = RedrawWindow(Some(h), None, None, RDW_FRAME | RDW_INVALIDATE);
        }
    }
}

/// The frame of a menu window, in the color of the menu.
unsafe extern "system" fn edge_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM, id: usize, _: usize) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(h, Some(edge_proc), id);
        }
        let done = DefSubclassProc(h, msg, w, l);
        if msg == WM_NCPAINT {
            LOOK.with_borrow(|look| {
                let Some(look) = look else { return };
                let (mut own, mut client) = (RECT::default(), RECT::default());
                let mut at = POINT::default();
                let _ = GetWindowRect(h, &mut own);
                let _ = GetClientRect(h, &mut client);
                let _ = ClientToScreen(h, &mut at);
                let (x, y) = (at.x - own.left, at.y - own.top);
                let dc = GetWindowDC(Some(h));
                ExcludeClipRect(dc, x, y, x + client.right, y + client.bottom);
                let all = RECT { left: 0, top: 0, right: own.right - own.left, bottom: own.bottom - own.top };
                FillRect(dc, &all, look.back);
                ReleaseDC(Some(h), dc);
            });
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn command_ids_are_unique_and_non_overlapping() {
        let fixed = [
            START_DEFAULT,
            CUSTOM,
            UNTIL,
            PAUSE_RESUME,
            EXTEND,
            SNOOZE,
            CANCEL,
            SETTINGS,
            QUIT,
            POMODORO,
            POMODORO_NEXT,
        ];
        let set: HashSet<u32> = fixed.into_iter().collect();
        assert_eq!(set.len(), fixed.len());
        assert!(fixed.iter().all(|&id| id > 0 && id < QUICK));
        assert!(QUICK + crate::core::QUICK_MINUTES.len() as u32 <= RECENT);
    }

    #[test]
    fn color_and_rgb_helpers() {
        let c = color(0x23252f);
        assert!((c.r - 0x23 as f32 / 255.0).abs() < 1e-5);
        assert!((c.g - 0x25 as f32 / 255.0).abs() < 1e-5);
        assert!((c.b - 0x2f as f32 / 255.0).abs() < 1e-5);
        assert_eq!(c.a, 1.0);
        assert_eq!(rgb(0x112233), COLORREF(0x332211));
        let r = rect(1.0, 2.0, 3.0, 4.0);
        assert_eq!((r.left, r.top, r.right, r.bottom), (1.0, 2.0, 3.0, 4.0));
    }

    #[test]
    fn handle_ignores_non_menu_messages() {
        assert!(handle(WM_PAINT, LPARAM(0)).is_none());
        assert!(handle(WM_MEASUREITEM, LPARAM(0)).is_none()); // no active Look
        assert!(handle(WM_DRAWITEM, LPARAM(0)).is_none());
    }

    #[test]
    fn build_creates_nested_menu_and_tracks_rows() {
        let entries = vec![
            Entry::Item { id: START_DEFAULT, text: "Start".into(), glyph: '\u{E768}', enabled: true },
            Entry::Sub {
                text: "Quick".into(),
                glyph: '\u{E945}',
                items: vec![
                    Entry::Item { id: QUICK, text: "5 min".into(), glyph: '\u{E916}', enabled: true },
                ],
            },
            Entry::Separator,
            Entry::Item { id: QUIT, text: "Quit".into(), glyph: '\u{E7E8}', enabled: true },
        ];
        let mut rows = Vec::new();
        let hmenu = build(&entries, false, false, &mut rows).unwrap();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].text, "Start");
        assert!(rows[1].sub);
        assert_eq!(rows[2].text, "5 min");
        assert_eq!(rows[3].text, "Quit");
        unsafe {
            assert_eq!(GetMenuItemCount(Some(hmenu)), 4);
            let _ = DestroyMenu(hmenu);
        }
    }
}
