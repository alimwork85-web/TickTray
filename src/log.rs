// Minimal log in %APPDATA%\TickTray\TickTray.log, like logging in v0.3.4.
use std::{fs::OpenOptions, io::Write};
use windows::Win32::System::SystemInformation::GetLocalTime;

pub fn info(msg: &str) {
    write("INFO", msg);
}

pub fn error(msg: &str) {
    write("ERROR", msg);
}

pub fn warning(msg: &str) {
    write("WARNING", msg);
}

/// "YYYY-MM-DD HH:MM:SS,mmm" in local time, the format of logging's %(asctime)s.
fn timestamp(year: u16, month: u16, day: u16, hour: u16, minute: u16, second: u16, millis: u16) -> String {
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02},{millis:03}")
}

fn write(level: &str, msg: &str) {
    if cfg!(test) {
        return; // tests never touch the user's real log
    }
    let st = unsafe { GetLocalTime() };
    let stamp = timestamp(st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, st.wMilliseconds);
    let dir = crate::config::app_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(dir.join("TickTray.log")) {
        let _ = writeln!(f, "{stamp} {level} {msg}");
    }
}

#[cfg(test)]
mod tests {
    use super::timestamp;

    #[test]
    fn timestamp_pads_every_field() {
        assert_eq!(timestamp(2026, 1, 2, 3, 4, 5, 6), "2026-01-02 03:04:05,006");
        assert_eq!(timestamp(2026, 12, 10, 14, 5, 9, 123), "2026-12-10 14:05:09,123");
        assert_eq!(timestamp(2026, 11, 30, 0, 0, 0, 0), "2026-11-30 00:00:00,000");
        assert_eq!(timestamp(2026, 12, 31, 23, 59, 59, 999), "2026-12-31 23:59:59,999");
    }
}
