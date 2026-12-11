// What the New Timer card's fields mean: minutes, or a wall-clock time (HH:mm).

/// What was typed in the duration field.
#[derive(Debug, PartialEq)]
pub enum Typed {
    Minutes(i64),
    Clock(u32, u32),
}

/// Arabic-Indic and Persian digits become 0-9, so an Arabic keyboard works too.
pub fn western_digits(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
            '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
            _ => c,
        })
        .collect()
}

/// "14:30", "9:05", "9.05" or "1430" (24-hour).
pub fn parse_clock(s: &str) -> Option<(u32, u32)> {
    let s = western_digits(s.trim());
    let (h, m) = match s.split_once([':', '.', '٫']) {
        Some((h, m)) if (1..=2).contains(&h.len()) && m.len() == 2 => (h, m),
        None if s.len() == 4 => s.split_at(2),
        _ => return None,
    };
    if !h.chars().chain(m.chars()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    let (h, m) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

/// The duration field takes whole minutes, or a clock time as if typed in the Until tab.
pub fn parse_duration(s: &str) -> Option<Typed> {
    let t = western_digits(s.trim());
    if !t.is_empty() && t.len() <= 5 && t.chars().all(|c| c.is_ascii_digit()) {
        return t.parse().ok().filter(|m| *m > 0).map(Typed::Minutes);
    }
    parse_clock(&t).map(|(h, m)| Typed::Clock(h, m))
}

/// Seconds from `now` (seconds since local midnight) to the next h:m; a time already past means tomorrow.
pub fn seconds_until(now: u32, h: u32, m: u32) -> u32 {
    let target = (h * 60 + m) * 60;
    if target > now { target - now } else { target + 24 * 3600 - now }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clocks() {
        assert_eq!(parse_clock("14:30"), Some((14, 30)));
        assert_eq!(parse_clock(" 9:05 "), Some((9, 5)));
        assert_eq!(parse_clock("0905"), Some((9, 5)));
        assert_eq!(parse_clock("٢٣:٥٩"), Some((23, 59)));
        assert_eq!(parse_clock("24:00"), None);
        assert_eq!(parse_clock("12:60"), None);
        assert_eq!(parse_clock("1:5"), None);
        assert_eq!(parse_clock("ab:cd"), None);
        assert_eq!(parse_clock(""), None);
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("25"), Some(Typed::Minutes(25)));
        assert_eq!(parse_duration("٤٥"), Some(Typed::Minutes(45)));
        assert_eq!(parse_duration("14:30"), Some(Typed::Clock(14, 30)));
        assert_eq!(parse_duration("0"), None);
        assert_eq!(parse_duration("-5"), None);
        assert_eq!(parse_duration("999999"), None);
        assert_eq!(parse_duration(""), None);
    }

    #[test]
    fn until_crosses_midnight() {
        let at = |h: u32, m: u32, s: u32| (h * 60 + m) * 60 + s;
        assert_eq!(seconds_until(at(14, 29, 30), 14, 30), 30);
        assert_eq!(seconds_until(at(23, 50, 0), 0, 10), 20 * 60);
        assert_eq!(seconds_until(at(14, 30, 0), 14, 30), 24 * 3600); // exactly now: tomorrow
        assert_eq!(seconds_until(at(15, 0, 0), 14, 0), 23 * 3600);
        assert_eq!(seconds_until(at(23, 59, 59), 0, 0), 1);
        assert_eq!(seconds_until(at(0, 0, 0), 0, 0), 24 * 3600);
    }

    #[test]
    fn edge_clocks_and_durations() {
        for (s, h, m) in [
            ("00:00", 0, 0),
            ("23:59", 23, 59),
            ("7:30", 7, 30),
            ("07.30", 7, 30),
            ("٠٧:٣٠", 7, 30),
            ("۱۴:۳۰", 14, 30),
            ("  23:59  ", 23, 59),
        ] {
            assert_eq!(parse_clock(s), Some((h, m)), "parse_clock({s:?})");
            assert_eq!(parse_duration(s), Some(Typed::Clock(h, m)), "parse_duration({s:?})");
        }
        // Five digits are minutes; six are neither minutes nor a clock time.
        assert_eq!(parse_clock("12345"), None);
        assert_eq!(parse_duration("12345"), Some(Typed::Minutes(12345)));
        assert_eq!(parse_clock("123456"), None);
        assert_eq!(parse_duration("123456"), None);
    }
}
