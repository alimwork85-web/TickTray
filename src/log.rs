// Minimal error log in %APPDATA%\TickTray\TickTray.log, like logging.exception() in v0.3.4.
use std::{fs::OpenOptions, io::Write, time::SystemTime};

pub fn error(msg: &str) {
    write("ERROR", msg);
}

pub fn warning(msg: &str) {
    write("WARNING", msg);
}

fn write(level: &str, msg: &str) {
    if cfg!(test) {
        return; // tests never touch the user's real log
    }
    let secs = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let dir = crate::config::app_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(dir.join("TickTray.log")) {
        let _ = writeln!(f, "{secs} {level} {msg}");
    }
}
