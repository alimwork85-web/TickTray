// The notification-area icon: add, update (icon + tooltip), re-add after Explorer restarts, remove.
use crate::icon::{self, Face};
use windows::Win32::{
    Foundation::HWND,
    UI::{
        Shell::*,
        WindowsAndMessaging::{DestroyIcon, GetSystemMetrics, HICON, SM_CXSMICON, WM_APP},
    },
};

pub const CALLBACK: u32 = WM_APP + 1;
const ID: u32 = 1;

pub struct Tray {
    hwnd: HWND,
    icon: HICON,
    face: Option<Face>,
    tip: String,
}

impl Tray {
    pub fn new(hwnd: HWND) -> Self {
        Self { hwnd, icon: HICON::default(), face: None, tip: String::new() }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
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

    /// Shows `face` and `tip`; the icon is redrawn only when the face changed.
    pub fn set(&mut self, face: Face, tip: &str) {
        let redraw = self.face.as_ref() != Some(&face);
        if !redraw && self.tip == tip {
            return;
        }
        let old = self.icon;
        if redraw {
            let px = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
            match icon::render(&face, px) {
                Ok(h) => self.icon = h,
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

    /// Forces a redraw at the next `set` (after a DPI change, say).
    pub fn invalidate(&mut self) {
        self.face = None;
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
