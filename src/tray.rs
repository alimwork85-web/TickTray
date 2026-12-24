// The notification-area icon: add, update (icon + tooltip), re-add after Explorer restarts, remove.
use crate::icon::{self, Face};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint, MonitorFromRect},
    UI::{
        HiDpi::{GetDpiForMonitor, GetDpiForWindow, GetSystemMetricsForDpi, MDT_EFFECTIVE_DPI},
        Shell::*,
        WindowsAndMessaging::{DestroyIcon, HICON, SM_CXSMICON, WM_APP},
    },
};

pub const CALLBACK: u32 = WM_APP + 1;
const ID: u32 = 1;

pub struct Tray {
    hwnd: HWND,
    icon: HICON,
    face: Option<Face>,
    icon_px: i32,
    tip: String,
    /// When true, omits NIF_SHOWTIP so Windows sends NIN_POPUPOPEN/NIN_POPUPCLOSE for our hover card
    /// while still keeping szTip populated via NIF_TIP for screen readers.
    custom_popup: bool,
}

/// Small icon pixel size for a given DPI (16 at 100%, 20 at 125%, 24 at 150%, 32 at 200%).
pub fn icon_size_for_dpi(dpi: u32) -> i32 {
    unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi.max(96)) }.max(16)
}

impl Tray {
    pub fn new(hwnd: HWND) -> Self {
        Self { hwnd, icon: HICON::default(), face: None, icon_px: 0, tip: String::new(), custom_popup: true }
    }

    /// Screen rectangle of the notification icon, used to anchor the hover card.
    pub fn rect(&self) -> Option<RECT> {
        let ident = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: self.hwnd,
            uID: ID,
            ..Default::default()
        };
        unsafe { Shell_NotifyIconGetRect(&ident) }.ok()
    }

    /// Falls back to the standard Windows text tooltip if creating the custom hover card fails.
    pub fn set_custom_popup(&mut self, enabled: bool) {
        if self.custom_popup == enabled {
            return;
        }
        self.custom_popup = enabled;
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data()) };
    }

    fn current_dpi(&self) -> u32 {
        unsafe {
            let monitor = match self.rect() {
                Some(rc) => MonitorFromRect(&rc, MONITOR_DEFAULTTOPRIMARY),
                None => MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY),
            };
            let (mut x, mut y) = (0u32, 0u32);
            if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y).is_ok() && x >= 96 {
                return x;
            }
            let w_dpi = GetDpiForWindow(self.hwnd);
            if w_dpi >= 96 { w_dpi } else { 96 }
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        if !self.custom_popup {
            flags |= NIF_SHOWTIP;
        }
        let mut d = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: ID,
            uFlags: flags,
            uCallbackMessage: CALLBACK,
            hIcon: self.icon,
            ..Default::default()
        };
        let tip: Vec<u16> = self.tip.encode_utf16().take(d.szTip.len() - 1).collect();
        d.szTip[..tip.len()].copy_from_slice(&tip);
        d
    }

    /// Adds the icon; called again when Explorer restarts (TaskbarCreated).
    pub fn add(&self) {
        let mut d = self.data();
        unsafe {
            if !Shell_NotifyIconW(NIM_ADD, &d).as_bool() {
                crate::log::warning("Shell_NotifyIcon(NIM_ADD) failed");
            }
            d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &d);
        }
    }

    /// Shows `face` and `tip`; the icon is redrawn when the face or target DPI icon size changed.
    pub fn set(&mut self, face: Face, tip: &str) {
        let px = icon_size_for_dpi(self.current_dpi());
        let redraw = self.face.as_ref() != Some(&face) || self.icon_px != px;
        if !redraw && self.tip == tip {
            return;
        }
        let old = self.icon;
        if redraw {
            match icon::render(&face, px) {
                Ok(h) => {
                    self.icon = h;
                    self.icon_px = px;
                }
                Err(e) => crate::log::error(&format!("tray icon render failed: {e}")),
            }
            self.face = Some(face);
        }
        self.tip = tip.to_string();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &self.data());
            if old != self.icon && !old.is_invalid() {
                let _ = DestroyIcon(old);
            }
        }
    }

    /// A light Windows notification; silent, since the app rings its own chime.
    pub fn notify(&self, text: &str) {
        let mut d = self.data();
        d.uFlags |= NIF_INFO;
        d.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND;
        let title: Vec<u16> = "TickTray".encode_utf16().collect();
        d.szInfoTitle[..title.len()].copy_from_slice(&title);
        let info: Vec<u16> = text.encode_utf16().take(d.szInfo.len() - 1).collect();
        d.szInfo[..info.len()].copy_from_slice(&info);
        if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) }.as_bool() {
            crate::log::warning("the completion notification could not be shown");
        }
    }

    /// Forces a redraw at the next `set` (after a DPI change or taskbar restart).
    pub fn invalidate(&mut self) {
        self.face = None;
        self.icon_px = 0;
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            if !self.icon.is_invalid() {
                let _ = DestroyIcon(self.icon);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_size_scales_with_dpi() {
        assert_eq!(icon_size_for_dpi(96), 16);
        assert_eq!(icon_size_for_dpi(120), 20);
        assert_eq!(icon_size_for_dpi(144), 24);
        assert_eq!(icon_size_for_dpi(168), 28);
        assert_eq!(icon_size_for_dpi(192), 32);
    }
}
