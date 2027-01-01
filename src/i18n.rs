// Arabic / English UI strings. Numbers stay Western digits (0-9) in both languages.
use std::sync::atomic::{AtomicBool, Ordering};

const STRINGS: &[(&str, &str, &str)] = &[
    ("tip_idle", "TickTray - متوقف", "TickTray - Idle"),
    ("tip_done", "TickTray - انتهى الوقت!", "TickTray - Time's up!"),
    ("tip_paused", "متوقف مؤقتًا {time}", "Paused {time}"),
    ("tip_paused_named", "{name} — متوقف مؤقتًا {time}", "{name} — Paused {time}"),
    ("start_default", "بدء العداد ({mm})", "Start timer ({mm})"),
    ("quick", "أوقات سريعة", "Quick times"),
    ("quick_item", "{mm}", "{mm}"),
    ("custom", "تحديد وقت مخصص...", "Custom time..."),
    ("until", "حتى الساعة...", "Until a time..."),
    ("until_title", "المؤقت حتى الساعة", "Timer until a time"),
    ("until_label", "الوقت (بنظام 24 ساعة):", "Time (24-hour):"),
    ("until_too_long", "المدة تتجاوز الحد الأقصى ({mm}).", "Longer than the maximum duration ({mm})."),
    ("pause", "إيقاف مؤقت", "Pause"),
    ("resume", "استئناف", "Resume"),
    ("extend5", "إضافة 5 دقائق", "+5 min"),
    ("snooze", "تأجيل ({mm})", "Snooze ({mm})"),
    ("cancel_timer", "إلغاء العداد", "Cancel timer"),
    ("settings_menu", "الإعدادات...", "Settings..."),
    ("quit", "خروج", "Quit"),
    ("custom_title", "ضبط العداد المخصص", "Custom timer"),
    ("custom_label", "أدخل عدد الدقائق:", "Minutes:"),
    ("name_label", "الاسم (اختياري)", "Name (optional)"),
    ("notif", "⏱ انتهى وقت العداد التنازلي! انقر هنا للتأجيل.", "⏱ Time's up! Click here to snooze."),
    ("notif_named", "⏱ انتهى وقت «{name}»! انقر هنا للتأجيل.", "⏱ {name} is done! Click here to snooze."),
    ("already_running", "TickTray يعمل بالفعل في منطقة الإشعارات.", "TickTray is already running in the system tray."),
    ("crash", "حدث خطأ غير متوقع وسيُغلق TickTray. التفاصيل في TickTray.log.", "An unexpected error occurred and TickTray will close. Details are in TickTray.log."),
    ("start_failed", "تعذّر تشغيل TickTray. التفاصيل في TickTray.log.", "TickTray could not start. Details are in TickTray.log."),
    ("save_failed", "تعذّر حفظ الإعدادات.", "Could not save the settings."),
    ("error_msg", "حدث خطأ أثناء التشغيل:", "An error occurred:"),
    // settings window
    ("win_title", "إعدادات TickTray", "TickTray Settings"),
    ("s_title", "الإعدادات", "Settings"),
    ("s_sub", "اضبط سلوك العداد كما يناسبك", "Tune the timer to your liking"),
    ("s_default", "المدة الافتراضية", "Default duration"),
    ("s_default_h", "تُستخدم عند بدء العداد بنقرة", "Used when you start with one click"),
    ("s_snooze", "مدة التأجيل", "Snooze length"),
    ("s_snooze_h", "بعد انتهاء الوقت", "After time is up"),
    ("s_max", "الحد الأقصى", "Maximum duration"),
    ("s_max_h", "أعلى مدة يمكن ضبطها", "The longest timer you can set"),
    ("s_sound", "صوت التنبيه", "Alert sound"),
    ("s_sound_h", "نغمة عند انتهاء الوقت", "A tone when time is up"),
    ("s_auto", "التشغيل مع Windows", "Start with Windows"),
    ("s_auto_h", "يبدأ تلقائياً عند تسجيل الدخول", "Launches automatically at sign-in"),
    ("s_lang", "اللغة / Language", "Language / اللغة"),
    ("s_lang_h", "لغة القوائم والنوافذ", "Language of menus and windows"),
    ("save", "حفظ", "Save"),
    ("cancel", "إلغاء", "Cancel"),
    ("ok", "موافق", "OK"),
    ("min_suffix", " د", " min"),
    ("new_title", "مؤقّت جديد", "New timer"),
    ("tab_minutes", "مدة", "Duration"),
    ("tab_until", "حتى الساعة", "Until"),
    ("start", "ابدأ", "Start"),
    ("bad_minutes", "اكتب عدد الدقائق، أو وقتًا مثل 14:30.", "Type minutes, or a time like 14:30."),
    ("done", "انتهى الوقت!", "Time's up!"),
    ("stop_alarm", "إيقاف", "Stop"),
    ("bad_clock", "اكتب الوقت بنظام 24 ساعة، مثل 14:30.", "Type a 24-hour time, like 14:30."),
    ("replaced_title", "تم استبدال المؤقت السابق", "Previous timer replaced"),
    ("replaced_sub", "كان متبقيًا {time}", "{time} was left"),
    ("replaced_sub_named", "«{name}» — كان متبقيًا {time}", "{name} — {time} left"),
    ("undo", "تراجع", "Undo"),
    ("s_hotkey_taken", "الاختصار Ctrl+Alt+T محجوز لدى تطبيق آخر", "Shortcut Ctrl+Alt+T is in use by another app"),
    // hover card, completion pill elapsed, live preview, recent timers
    ("hover_idle", "متوقف", "Idle"),
    ("hover_idle_hint", "انقر لبدء العداد ({mm})", "Click to start ({mm})"),
    ("hover_paused", "متوقف مؤقتًا", "Paused"),
    ("hover_ends", "ينتهي {time}", "Ends {time}"),
    ("hover_ends_tomorrow", "ينتهي غدًا {time}", "Ends tomorrow {time}"),
    ("finished_now", "انتهى الآن", "Finished just now"),
    ("finished_ago", "انتهى قبل {dur}", "Finished {dur} ago"),
    ("preview_today", "ينتهي {time}، بعد {dur}", "Ends {time}, in {dur}"),
    ("preview_tomorrow", "ينتهي غدًا {time}، بعد {dur}", "Ends tomorrow {time}, in {dur}"),
    ("less_than_min", "أقل من دقيقة", "less than 1 min"),
    ("recent_item", "{name} ({mm})", "{name} ({mm})"),
    // pomodoro cycles
    ("pomodoro_menu", "بومودورو (25/5)", "Pomodoro (25/5)"),
    ("pomodoro_next", "المرحلة التالية ({phase}، {mm})", "Next phase ({phase}, {mm})"),
    ("pomo_work", "تركيز {n}/{total}", "Focus {n}/{total}"),
    ("pomo_short_break", "استراحة قصيرة {n}/{total}", "Short break {n}/{total}"),
    ("pomo_long_break", "استراحة طويلة {n}/{total}", "Long break {n}/{total}"),
    ("pomo_next_btn", "التالي ({mm})", "Next ({mm})"),
];

/// True while the UI language is Arabic.
static ARABIC: AtomicBool = AtomicBool::new(true);

#[cfg(test)]
pub static LANG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Keeps Western digits in the tooltip pointing the right way.
pub const LRM: char = '\u{200E}';

/// "en" selects English; every other value (including "ar") selects Arabic, like i18n.py.
pub fn set_language(lang: &str) {
    ARABIC.store(lang != "en", Ordering::SeqCst);
}

#[allow(dead_code)] // kept for parity with i18n.py; used by tests
pub fn current() -> &'static str {
    if is_rtl() { "ar" } else { "en" }
}

pub fn is_rtl() -> bool {
    ARABIC.load(Ordering::SeqCst)
}

fn find(key: &str) -> Option<(&'static str, &'static str)> {
    STRINGS.iter().find(|entry| entry.0 == key).map(|entry| (entry.1, entry.2))
}

fn text(key: &str) -> Option<&'static str> {
    find(key).map(|(ar, en)| if is_rtl() { ar } else { en })
}

/// The text for `key` in the current language; an unknown key is returned as-is.
pub fn t(key: &'static str) -> &'static str {
    text(key).unwrap_or(key)
}

/// Like `t`, then replaces every `{name}` placeholder with its argument.
pub fn tf(key: &str, args: &[(&str, &str)]) -> String {
    let mut out = text(key).unwrap_or(key).to_owned();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// A number of minutes with the Arabic form for 1, 2, 3-10 and the rest.
pub fn minutes_text(n: i64) -> String {
    if !is_rtl() {
        return format!("{n} min");
    }
    match n {
        1 => "دقيقة".to_owned(),
        2 => "دقيقتان".to_owned(),
        3..=10 => format!("{n} دقائق"),
        _ => format!("{n} دقيقة"),
    }
}

/// Minutes in Arabic genitive case after prepositions ("قبل" / "بعد"), built on `minutes_text`.
fn minutes_text_genitive(n: i64) -> String {
    if is_rtl() && n == 2 {
        return "دقيقتين".to_owned();
    }
    minutes_text(n)
}

fn hours_text_genitive(h: i64) -> String {
    if !is_rtl() {
        return format!("{h} h");
    }
    match h {
        1 => "ساعة".to_owned(),
        2 => "ساعتين".to_owned(),
        3..=10 => format!("{h} ساعات"),
        _ => format!("{h} ساعة"),
    }
}

/// Human duration for "in ..." / "... ago" phrases using `minutes_text` Arabic plural rules and Western digits.
pub fn duration_text(total_minutes: i64) -> String {
    let m = total_minutes.max(1);
    if m < 60 {
        return minutes_text_genitive(m);
    }
    let h = m / 60;
    let rem = m % 60;
    if rem == 0 {
        hours_text_genitive(h)
    } else if is_rtl() {
        format!("{} و{}", hours_text_genitive(h), minutes_text_genitive(rem))
    } else {
        format!("{} {}", hours_text_genitive(h), minutes_text(rem))
    }
}

/// "Finished just now" or "Finished 3 min ago" (with Western digits 0-9 in both languages).
pub fn finished_ago_text(elapsed_seconds: f64) -> String {
    let mins = (elapsed_seconds.max(0.0) / 60.0).floor() as i64;
    if mins <= 0 {
        t("finished_now").to_owned()
    } else {
        tf("finished_ago", &[("dur", &duration_text(mins))])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn table_has_unique_keys_and_non_empty_texts() {
        let mut keys = HashSet::new();
        for &(key, ar, en) in STRINGS {
            assert!(keys.insert(key), "duplicate key: {key}");
            assert!(!ar.trim().is_empty(), "missing Arabic text for {key}");
            assert!(!en.trim().is_empty(), "missing English text for {key}");
        }
    }

    // The language is process-wide, so every test that changes it lives here.
    #[test]
    fn language_texts_minutes_and_fallbacks() {
        let _guard = LANG_LOCK.lock().unwrap();
        set_language("ar");
        assert_eq!(current(), "ar");
        assert!(is_rtl());

        assert_eq!(t("tip_idle"), "TickTray - متوقف");
        assert_eq!(t("snooze"), "تأجيل ({mm})");
        assert_eq!(tf("snooze", &[("mm", &minutes_text(5))]), "تأجيل (5 دقائق)");
        assert_eq!(tf("notif_named", &[("name", "القهوة")]), "⏱ انتهى وقت «القهوة»! انقر هنا للتأجيل.");

        let arabic_minutes = [
            (1, "دقيقة"),
            (2, "دقيقتان"),
            (3, "3 دقائق"),
            (10, "10 دقائق"),
            (11, "11 دقيقة"),
            (20, "20 دقيقة"),
            (100, "100 دقيقة"),
        ];
        for (n, want) in arabic_minutes {
            assert_eq!(minutes_text(n), want, "Arabic minutes_text({n})");
        }
        // Same else branch as i18n.py: 0 and everything above 10 (except 3-10) take "n دقيقة".
        for n in [0, 99, 101, 102, 1440] {
            assert_eq!(minutes_text(n), format!("{n} دقيقة"), "Arabic minutes_text({n})");
        }

        set_language("en");
        assert_eq!(current(), "en");
        assert!(!is_rtl());

        assert_eq!(t("tip_idle"), "TickTray - Idle");
        assert_eq!(t("snooze"), "Snooze ({mm})");
        assert_eq!(tf("snooze", &[("mm", &minutes_text(5))]), "Snooze (5 min)");
        for n in [1, 2, 3, 10, 11, 20, 100] {
            assert_eq!(minutes_text(n), format!("{n} min"), "English minutes_text({n})");
        }

        assert_eq!(t("no_such_key"), "no_such_key");
        assert_eq!(tf("no_such_key", &[("x", "y")]), "no_such_key");

        set_language("fr");
        assert_eq!(current(), "ar");
        assert!(is_rtl());
        assert_eq!(t("tip_idle"), "TickTray - متوقف");

        // Duration and finished-ago helpers in Arabic and English (Western digits always).
        set_language("ar");
        assert_eq!(duration_text(1), "دقيقة");
        assert_eq!(duration_text(2), "دقيقتين");
        assert_eq!(duration_text(3), "3 دقائق");
        assert_eq!(duration_text(25), "25 دقيقة");
        assert_eq!(duration_text(60), "ساعة");
        assert_eq!(duration_text(120), "ساعتين");
        assert_eq!(duration_text(150), "ساعتين و30 دقيقة");
        assert_eq!(finished_ago_text(10.0), "انتهى الآن");
        assert_eq!(finished_ago_text(60.0), "انتهى قبل دقيقة");
        assert_eq!(finished_ago_text(125.0), "انتهى قبل دقيقتين");
        assert_eq!(finished_ago_text(185.0), "انتهى قبل 3 دقائق");

        set_language("en");
        assert_eq!(duration_text(25), "25 min");
        assert_eq!(duration_text(150), "2 h 30 min");
        assert_eq!(finished_ago_text(10.0), "Finished just now");
        assert_eq!(finished_ago_text(185.0), "Finished 3 min ago");
    }
}
