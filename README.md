<div align="center">

<img src="assets/banner.svg" width="100%" alt="TickTray: a tiny countdown timer for the Windows system tray">

# TickTray ⏱

**A tiny countdown timer that lives in your Windows system tray: one click to start, and it alerts you when time is up.**

![version](https://img.shields.io/badge/version-0.6.4-6366f1) ![platform](https://img.shields.io/badge/platform-Windows%2010%2F11-8b3dd6) ![license](https://img.shields.io/badge/license-MIT-22c55e) ![rust](https://img.shields.io/badge/Rust-2024-f74c00)

**English** · [العربية](#العربية)

[**⬇ Download TickTray.exe**](https://github.com/alimwork85-web/TickTray/releases/latest/download/TickTray.exe)

<img src="assets/settings.png" width="320" alt="Settings window">

</div>

---

# English

## Goal

Sometimes all you need is a quick timer: coffee on the stove, a break between work sessions, a reminder in 20 minutes. No heavy app, no window taking over your screen.
**TickTray** stays quietly in the system tray, shows the remaining time when you hover over its icon, and alerts you with a sound and a notification when time is up.

## Features

- 🖱️ **One click**: left-click the tray icon to start the timer; click again to pause or resume.
- 🔵 **Live icon**: the icon shows the minutes left (or hours, e.g. `2h`, past 99 minutes) above a tray that empties as time runs out, so you see it without hovering.
- 🔢 **Digits only**: hover to see the countdown, e.g. `19:36`, always in Western digits (0-9).
- ⚡ **Quick times**: 5 / 10 / 25 / 45 minutes from the Quick times submenu, or a custom time that the app remembers.
- 🕒 **Until a clock time**: Duration and Until are tabs in one card; type a time such as `14:30` in Duration and the timer runs until then. A time already past today means tomorrow.
- 🏷️ **Named timers**: an optional name up to 40 characters, shown in the tray tooltip and the notification.
- ➕ **+5 minutes**: extend a running or paused timer without starting over, up to your maximum duration.
- 🔔 **Repeating chime**: generated in memory with no sound files; it repeats until you Snooze or Stop and stops by itself after 60 seconds, falling back to Windows' `Alarm01.wav`.
- 🫧 **Completion pill**: above the taskbar with Snooze and Stop. It never takes the focus, so it shows during full-screen work and Focus Assist; a silent Windows notification appears too, and clicking it snoozes.
- 💾 **Survives a restart**: the timer keeps its place when you close and reopen the app; if it ended while closed, you get the finished mark and a notification.
- ⚙️ **Settings**: the v0.3.4 look, with default, snooze and maximum minutes, sound, start with Windows, and Arabic | English.
- 🌐 **Arabic and English**: switch the language from Settings (menus, notifications and windows, right-to-left for Arabic). The first run follows your Windows language, and the menu follows the light or dark theme.
- ⌨️ **Keyboard and hotkey**: Ctrl+Alt+T starts, pauses or resumes from any program.
- 🚀 **Start with Windows**, 🛡️ **single instance**, 🖥️ **per-monitor DPI**, and the tray icon is added again after an Explorer restart.
- 💤 **After sleep**: the deadline is resynced on resume, so a long timer stays accurate.
- 🪶 **Portable**: one `TickTray.exe`, about 360 KB, written in Rust with only `windows` and `serde_json`; no Python or Qt at run time.
- 🧾 **Log and clear errors**: the log lives in `%APPDATA%\TickTray\TickTray.log`, with a clear message if TickTray cannot start or hits an unexpected error.
- 🪟 **Short screens**: cards scroll (mouse wheel, touchpad, scroll bar, arrow keys, Page Up/Down, Home/End) while Save/Start stay visible; Tab reaches every field, toggle, the language switch and button: Space toggles, the arrows move the language switch, Enter and Esc work in the cards.
- ⏳ **Accurate**: time is computed from a fixed deadline, so it does not drift over long durations.

## What's new in 0.6.4

- **New icon**: a clock resting in a tray, on a blue tile. While the timer runs, the minutes left sit above the tray, and the tray empties as time runs out. The tile turns orange in the last minute and grey when paused, and a check mark appears when time is up.

## What's new in 0.6.3

- **Hourglass icon & unified dark tray style**: replaced the app and idle tray icon with a Slate + Indigo + Gold hourglass (`TickTray.ico` at 16–256px, `assets/TickTray-256.png`, and `assets/banner.svg`), and unified the running/finished tray states with the dark UI palette (`#23252F` with subtle `#6366F1` border and `#FFC531` highlights).

## What's new in 0.6.2

- **Clean exit**: choosing Quit no longer ends with a hidden crash that kept TickTray in memory for a few seconds.

## What's new in 0.6.1

- **New icon**: a countdown ring with a yellow clock hand replaces the check mark, which now appears only when time is up. While the timer runs, a yellow dot marks where the time left ends.

## What's new in 0.6.0

- **Pomodoro cycles (25/5)**: start a 4-cycle Pomodoro session directly from the tray menu (25 min focus, 5 min short breaks, 15 min long break after cycle 4), advance to the next phase from the menu or the completion pill, and persist across restarts.
- **Reproducible builds & safer signing**: pinned Rust toolchain via `rust-toolchain.toml`, temporary signing certificate cleanup inside `try/finally` in `release.yml`, and expanded unit test coverage across `card.rs`, `menu.rs`, `main.rs`, `core.rs`, and `config.rs`.

## What's new in 0.5.0

- **Talking tray icon**: calm slate icon with a `||` glyph when paused, amber seconds countdown (`:ss` with a dashed ring) during the last minute, and a 12-second gentle completion pulse that settles into a crisp check badge — never relying on color alone.
- **Hover card**: hovering the tray icon shows a non-focus-stealing card with a large smoothly depleting ring, remaining time, timer name, and end time (`Ends 14:30`), keeping tooltip text for screen readers and falling back automatically if needed.
- **Clearer completion pill**: enters with a completing ring and drawn checkmark animation, then shows and updates how long ago the timer finished (`Finished 3 min ago`).
- **Live preview while typing**: the New Timer card previews `Ends 14:30, in 25 min` (explicitly noting `tomorrow` when a clock time has passed), with proper Arabic plural forms and Western digits (0-9).
- **Motion inside cards**: the tab selection pill glides smoothly between tabs, and invalid fields shake briefly with a red outline.
- **Recent timers in the menu**: your last 3 distinct timers (name and duration) start with one click and persist locally in `config.json` (names are never written to the log).
- **Reliability fixes**: first click / `Ctrl+Alt+T` when finished dismisses the alert only (next click starts a timer) and Cancel works in Finished state; snooze, `+5 min`, and restarts keep the timer name; replacing an active timer shows a brief Undo banner; corrupt `config.json` files are moved aside without clobbering earlier backups and locked files are never overwritten; autostart updates stale EXE paths without enabling itself; dragged cards stay put during animations; DPI-aware tray icon sizing (`GetSystemMetricsForDpi`) refreshes on display/DPI change; a taken `Ctrl+Alt+T` hotkey is noted quietly in Settings; CI runs `cargo test --locked` before building.

## What's new in 0.4.1

<img src="assets/size-chart.svg" width="560" alt="EXE size: v0.3.4 26.7 MB, v0.4.1 0.33 MB">

- **A full rewrite in Rust** (edition 2024) with only two crates, `windows` and `serde_json`: no Python or Qt at run time, and one portable `TickTray.exe` of about 320 KB instead of about 26 MB.
- **A new tray menu**, owner-drawn to follow the light/dark theme and right-to-left in Arabic, with a Quick times submenu (5/10/25/45).
- **A new Timer card** with Duration and Until tabs, an optional name up to 40 characters, and a clock time typed in Duration starts an until-timer.
- **A completion pill** above the taskbar with Snooze and Stop, plus a silent Windows notification; the pill never takes the focus.
- **A chime generated in memory**, repeating until Snooze/Stop and stopping after 60 seconds, with `Alarm01.wav` as a fallback.
- **The smaller details**: per-monitor DPI, Western digits in Arabic too, and a log with a clear message if TickTray cannot start or hits an unexpected error.
- **Keyboard**: Tab reaches every field, toggle, the language switch and button: Space toggles, the arrows move the language switch, Enter and Esc work in the cards.
- **Digits while typing**: Arabic-Indic and Persian digits typed in a field turn into 0-9 as you type.
- Settings are read as is from v0.3.4, including a running or paused timer.

## Download and run

1. Go to [**Releases**](../../releases) and download `TickTray.exe`.
2. Run it directly: no installer, no admin rights. The icon appears in the system tray (it may be behind the ^ arrow).
3. Right-click the icon to open the menu.

> **Note:** the EXE carries an Authenticode signature (SHA-256, timestamped) with a self-signed certificate, so Windows shows the publisher name but does not trust it by default. SmartScreen may still warn on first run. Click "More info", then "Run anyway".

Settings are stored in `%APPDATA%\TickTray\config.json`, and the log in `TickTray.log` next to it. An existing v0.3.4 `config.json` is read as is, including a running or paused timer.

## Run from source

Build with Rust stable and the MSVC toolchain, plus the Windows 10/11 SDK (for `rc.exe`):

```bash
cargo build --release
```

The output is `target\release\TickTray.exe`, and the version in the file properties comes from `Cargo.toml`.

The Python v0.3.4 source stays available under the tag [`v0.3.4`](../../tree/v0.3.4).

## Project layout

| File | Role |
|---|---|
| `src/main.rs` | App entry: host window, hotkey, tray, menu wiring, tick and resume messages |
| `src/core.rs` | Timer state machine, deadlines and persistence across restarts |
| `src/config.rs` | Loading, validating and saving `config.json`; start with Windows |
| `src/i18n.rs` | Arabic / English strings and Western-digit number formatting |
| `src/parse.rs` | Parsing minutes and `HH:mm` clock times from the New Timer card |
| `src/card.rs` | Floating card engine: Direct2D window, theme, layout, fields, scrolling |
| `src/new_timer.rs` | New Timer card: Duration and Until tabs, optional name, Start |
| `src/settings.rs` | Settings card with the v0.3.4 layout |
| `src/pill.rs` | Completion pill and Undo banner above the taskbar |
| `src/hover.rs` | Non-focus-stealing hover card with smooth progress ring and end time |
| `src/menu.rs` | Owner-drawn tray menu, light/dark and right-to-left in Arabic |
| `src/tray.rs` | Notification-area icon: add, update, re-add after Explorer, remove |
| `src/icon.rs` | Live tray icon drawn with Direct2D and DirectWrite |
| `src/sound.rs` | Chime generated in memory, with the Windows sound fallback |
| `src/log.rs` | Timestamped log in `%APPDATA%\TickTray\TickTray.log` |
| `build.rs` | Embeds the icon, VERSIONINFO and manifest through `rc.exe` |

## License

Released under the [MIT License](LICENSE): free to use, modify and share.

## Tags

`#TickTray` `#Timer` `#CountdownTimer` `#SystemTray` `#Windows` `#Windows11` `#Rust` `#Productivity` `#Pomodoro` `#Arabic` `#RTL` `#Bilingual`

---

<div dir="rtl">

# العربية

## الهدف

أحياناً كل ما تحتاجه عدّاد سريع: قهوة على النار، استراحة بين جلسات العمل، أو تذكير بعد 20 دقيقة. لا تحتاج تطبيقاً ثقيلاً ولا نافذة تشغل الشاشة.
**TickTray** يبقى هادئاً في منطقة الإشعارات، ويُظهر لك الوقت المتبقي بمجرد أن تمرّ بالفأرة على أيقونته، ثم يُنبّهك بصوت وإشعار عند الانتهاء.

## المميزات

- 🖱️ **نقرة واحدة**: نقرة يسار على أيقونة منطقة الإشعارات تبدأ العداد، ونقرة أخرى توقفه مؤقتاً أو تستأنفه.
- 🔵 **أيقونة حيّة**: تعرض الأيقونة الدقائق المتبقية (أو الساعات مثل `2h` بعد 99 دقيقة) فوق صينية تفرغ كلما نقص الوقت، فتراها دون المرور بالفأرة.
- 🔢 **أرقام فقط**: عند مرور الفأرة يظهر العدّ التنازلي مثل `19:36`، وبأرقام غربية (0-9) دائماً.
- ⚡ **أوقات سريعة**: 5 / 10 / 25 / 45 دقيقة من قائمة «أوقات سريعة»، أو وقت مخصص يتذكّره البرنامج.
- 🕒 **حتى الساعة**: «مدة» و«حتى الساعة» تبويبان في بطاقة واحدة؛ اكتب وقتاً مثل `14:30` في «مدة» فيعمل المؤقت حتى ذلك الوقت، وإن كان قد مضى اليوم فسيحسبه للغد.
- 🏷️ **اسم للمؤقت**: اسم اختياري حتى 40 حرفاً يظهر في تلميح الأيقونة وفي الإشعار.
- ➕ **+5 دقائق**: مدّد عدّاداً يعمل أو متوقفاً مؤقتاً دون البدء من جديد، وحتى الحد الأقصى.
- 🔔 **نغمة متكررة**: تُولَّد في الذاكرة بلا ملفات صوت، وتتكرر حتى التأجيل أو الإيقاف، وتتوقف وحدها بعد 60 ثانية، وبديلها `Alarm01.wav` من Windows.
- 🫧 **بطاقة الانتهاء**: تظهر فوق شريط المهام وفيها «تأجيل» و«إيقاف». لا تسحب التركيز أبداً، لذلك تظهر أثناء العمل بملء الشاشة ومع «تركيز المساعدة»، ويظهر إشعار Windows صامت أيضاً (النقر عليه يؤجّل).
- 💾 **يبقى بعد إعادة التشغيل**: يحفظ المؤقت مكانه عند إغلاق البرنامج وفتحه؛ وإن انتهى أثناء الإغلاق تجد علامة الانتهاء وإشعاراً.
- ⚙️ **الإعدادات**: بالمظهر نفسه في v0.3.4: المدة الافتراضية ومدة التأجيل والحد الأقصى، والصوت، والتشغيل مع Windows، والعربية | English.
- 🌐 **عربي وإنجليزي**: بدّل اللغة من الإعدادات (القوائم والإشعارات والنوافذ، ومن اليمين إلى اليسار في العربية). في أول تشغيل يتبع لغة Windows لديك، وتتبع القائمة الوضع الفاتح أو الداكن.
- ⌨️ **لوحة المفاتيح والاختصار**: Ctrl+Alt+T يبدأ أو يوقف مؤقتاً أو يستأنف من أي برنامج.
- 🚀 **التشغيل مع Windows**، و🛡️ **نسخة واحدة فقط**، و🖥️ **دقة لكل شاشة**، وتُعاد أيقونة منطقة الإشعارات بعد إعادة تشغيل Explorer.
- 💤 **بعد النوم**: يُعاد ضبط موعد الانتهاء عند الاستئناف، فيبقى المؤقت الطويل دقيقاً.
- 🪶 **محمول**: ملف `TickTray.exe` واحد بنحو 360 KB، مكتوب بـ Rust بمكتبتين فقط `windows` و`serde_json`؛ بلا Python أو Qt عند التشغيل.
- 🧾 **سجل ورسائل واضحة**: السجل في `%APPDATA%\TickTray\TickTray.log`، مع رسالة واضحة إذا تعذّر تشغيل TickTray أو حدث خطأ غير متوقع.
- 🪟 **الشاشات القصيرة**: تُمرَّر البطاقات (عجلة الفأرة، لوحة اللمس، شريط التمرير، الأسهم، Page Up/Down، Home/End) مع بقاء «حفظ» و«ابدأ» ظاهرين دائماً، ويصل Tab إلى كل حقل ومفتاح ومبدّل اللغة وزر: المسافة تبدّل المفتاح، والأسهم تحرّك مبدّل اللغة، وEnter وEsc يعملان في البطاقات.
- ⏳ **دقيق**: يحسب الوقت من موعد انتهاء ثابت، فلا يتراكم عليه انحراف مع طول المدة.

## الجديد في 0.6.4

- **أيقونة جديدة**: ساعة في صينية على خلفية زرقاء. في أثناء العدّ تظهر الدقائق المتبقية فوق الصينية، وتفرغ الصينية كلما مضى الوقت. تصير الخلفية برتقالية في الدقيقة الأخيرة ورمادية عند الإيقاف المؤقت، وتظهر علامة الصح إذا انتهى الوقت.

## الجديد في 0.6.3

- **أيقونة الساعة الرملية والمظهر الداكن الموحّد**: اعتماد أيقونة الساعة الرملية (Slate + Indigo + ذهبي) للتطبيق وحالة السكون في شريط النظام مع توحيد حالات العدّ والانتهاء على الخلفية الداكنة `#23252F` بإطار نيلي `#6366F1` ولمسات ذهبية `#FFC531`.

## الجديد في 0.6.2

- **خروج نظيف**: كان البرنامج ينهار خفيةً عند الخروج ويبقى في الذاكرة ثوانيَ، فأُصلح ذلك.

## الجديد في 0.6.1

- **أيقونة جديدة**: حلقة عدّ فيها عقرب أصفر مكان علامة الصح، وصارت علامة الصح لا تظهر إلا إذا انتهى الوقت. وفي أثناء العدّ تدلّ نقطة صفراء على آخر الوقت المتبقي.

## الجديد في 0.6.0

- **دورات بومودورو (25/5)**: ابدأ جلسة بومودورو من 4 دورات مباشرة من القائمة (25 دقيقة تركيز، 5 دقائق استراحة قصيرة، و15 دقيقة استراحة طويلة بعد الدورة الرابعة)، وانتقل للمرحلة التالية من القائمة أو بطاقة الانتهاء، مع الحفظ عبر إعادة التشغيل.
- **قابلية تكرار البناء وتوقيع أكثر أمانًا**: تثبيت نسخة Rust عبر `rust-toolchain.toml`، وحذف شهادة التوقيع المؤقتة داخل `try/finally` في `release.yml`، وتوسيع الاختبارات لتشمل `card.rs` و`menu.rs` و`main.rs` و`core.rs` و`config.rs`.

## الجديد في 0.5.0

- **أيقونة تتكلم**: مظهر هادئ مع علامة الإيقاف `||` عند التوقف المؤقت، وعدّ الثواني في آخر دقيقة بلون كهرماني (`:ss` مع حلقة متقطعة)، ونبض هادئ لمدة 12 ثانية عند الانتهاء ثم ثبات على شارة صح واضحة — دون الاعتماد على اللون وحده.
- **بطاقة عند التمرير**: عند تمرير المؤشر فوق الأيقونة تظهر بطاقة لا تسرق التركيز بحلقة كبيرة تتناقص بسلاسة مع المتبقي والاسم و«ينتهي 14:30»، مع إبقاء نص التلميح لقارئات الشاشة والتراجع التلقائي عند الحاجة.
- **لوحة انتهاء أوضح**: تدخل بحركة مع حلقة تكتمل وعلامة صح تُرسم، ثم تعرض «انتهى قبل 3 دقائق» وتحدّثه تلقائيًا.
- **معاينة حية أثناء الكتابة**: تعرض بطاقة «مؤقّت جديد» سطرًا حيًا مثل «ينتهي 14:30، بعد 25 دقيقة» مع ذكر «غدًا» بوضوح حين تكون الساعة قد مضت، وبصيغ الجمع العربية وأرقام غربية (0-9).
- **حركة داخل البطاقات**: ينزلق لون الاختيار بسلاسة بين التبويبين، ويهتز الحقل اهتزازة قصيرة عند الخطأ.
- **أوقاتك في القائمة**: آخر 3 مؤقتات مختلفة باسمها ومدتها تبدأ بنقرة واحدة وتُحفظ محليًا في `config.json` دون تسجيل الأسماء في السجل.
- **إصلاحات وثبات**: النقرة الأولى أو `Ctrl+Alt+T` عند الانتهاء تُسكت التنبيه فقط وخيار «إلغاء العداد» يعمل عند الانتهاء؛ التأجيل و`+5 دقائق` وإعادة التشغيل تحافظ على الاسم؛ استبدال مؤقت عامل يعرض لوحة «تراجع» قصيرة؛ ملف `config.json` التالف يُنقل جانبًا باسم غير ماحق ولا يُكتب فوق الملف المقفل؛ مسار التشغيل مع Windows يُصحّح تلقائيًا إن كان مفعّلًا؛ البطاقة لا تقفز بعد سحبها؛ أيقونة الصينية تتكيّف مع تغيّر DPI؛ تنبيه هادئ في الإعدادات عند حجز `Ctrl+Alt+T`؛ وتشغيل `cargo test --locked` قبل البناء في النشر.

## الجديد في 0.4.1

<img src="assets/size-chart.svg" width="560" alt="حجم الملف: v0.3.4 بحجم 26.7 MB، وv0.4.1 بحجم 0.33 MB">

- **إعادة كتابة كاملة بـ Rust** (إصدار 2024) بمكتبتين فقط، `windows` و`serde_json`: بلا Python أو Qt عند التشغيل، وملف `TickTray.exe` محمول واحد بنحو 320 KB بدل نحو 26 MB.
- **قائمة جديدة** في منطقة الإشعارات، مرسومة بالكامل لتتبع الوضع الفاتح أو الداكن وتعمل من اليمين إلى اليسار في العربية، وفيها قائمة فرعية «أوقات سريعة» (5/10/25/45).
- **بطاقة «مؤقّت جديد»**: تبويبا «مدة» و«حتى الساعة»، واسم اختياري حتى 40 حرفاً، ووقت مثل `14:30` تكتبه في «مدة» فيبدأ مؤقتاً حتى الساعة.
- **بطاقة الانتهاء** فوق شريط المهام وفيها «تأجيل» و«إيقاف»، مع إشعار Windows صامت؛ ولا تسحب البطاقة التركيز أبداً.
- **نغمة تُولَّد في الذاكرة**، تتكرر حتى التأجيل أو الإيقاف وتتوقف بعد 60 ثانية، وبديلها `Alarm01.wav`.
- **تفاصيل أصغر**: دقة لكل شاشة، وأرقام غربية في العربية أيضاً، وسجل في `%APPDATA%\TickTray\TickTray.log` مع رسالة واضحة إذا تعذّر تشغيل TickTray أو حدث خطأ غير متوقع.
- **لوحة المفاتيح**: يصل Tab إلى كل حقل ومفتاح ومبدّل اللغة وزر: المسافة تبدّل المفتاح، والأسهم تحرّك مبدّل اللغة، وEnter وEsc يعملان في البطاقات.
- **الأرقام أثناء الكتابة**: الأرقام العربية-الهندية والفارسية المكتوبة في أي حقل تتحول إلى 0-9 أثناء الكتابة.
- الإعدادات تُقرأ كما هي من v0.3.4، بما فيها مؤقت يعمل أو متوقف مؤقتاً.

## التحميل والتشغيل

1. افتح صفحة [**Releases**](../../releases) وحمّل `TickTray.exe`.
2. شغّله مباشرة، فلا يحتاج تثبيتاً ولا صلاحيات مدير. ستجد الأيقونة في منطقة الإشعارات (قد تكون خلف السهم ^).
3. انقر بيمين الفأرة على الأيقونة لفتح القائمة.

> **تنبيه:** الملف موقَّع رقمياً (SHA-256 ومختوم بالوقت) بشهادة موقّعة ذاتياً، لذلك تُظهر Windows اسم الناشر لكنها لا تثق بالشهادة تلقائياً. قد يعرض SmartScreen تحذيراً عند أول تشغيل. اختر «مزيد من المعلومات» ثم «تشغيل على أي حال».

تُحفظ إعداداتك في `%APPDATA%\TickTray\config.json`، والسجل في `TickTray.log` بجانبه. ويُقرأ ملف `config.json` من v0.3.4 كما هو، بما فيه مؤقت يعمل أو متوقف مؤقتاً.

## التشغيل من المصدر

ابنِ بـ Rust المستقر مع سلسلة أدوات MSVC، ومع Windows 10/11 SDK (من أجل `rc.exe`):

```bash
cargo build --release
```

الناتج في `target\release\TickTray.exe`، ورقم الإصدار الظاهر في خصائص الملف مصدره `Cargo.toml`.

مصدر نسخة Python v0.3.4 باقٍ تحت الوسم [`v0.3.4`](../../tree/v0.3.4).

## بنية المشروع

| الملف | الدور |
|---|---|
| `src/main.rs` | نقطة الدخول: نافذة المضيف، والاختصار، والأيقونة، وربط القائمة، ورسائل العدّ والاستئناف |
| `src/core.rs` | آلة حالات المؤقت ومواعيد الانتهاء وحفظه بين التشغيلات |
| `src/config.rs` | تحميل `config.json` والتحقق منه وحفظه؛ والتشغيل مع Windows |
| `src/i18n.rs` | نصوص عربية وإنجليزية وتنسيق الأرقام الغربية |
| `src/parse.rs` | قراءة الدقائق وأوقات `HH:mm` من بطاقة «مؤقّت جديد» |
| `src/card.rs` | محرك البطاقات العائمة: نافذة Direct2D والسمة والتخطيط والحقول والتمرير |
| `src/new_timer.rs` | بطاقة «مؤقّت جديد»: تبويبا «مدة» و«حتى الساعة»، والاسم الاختياري، و«ابدأ» |
| `src/settings.rs` | بطاقة الإعدادات بتخطيط v0.3.4 |
| `src/pill.rs` | بطاقة الانتهاء ولوحة التراجع فوق شريط المهام |
| `src/hover.rs` | بطاقة التمرير بحلقة التقدّم السلسة وموعد الانتهاء دون سرقة التركيز |
| `src/menu.rs` | قائمة منطقة الإشعارات المرسومة، بالوضعين الفاتح والداكن ومن اليمين إلى اليسار |
| `src/tray.rs` | أيقونة منطقة الإشعارات: الإضافة والتحديث وإعادة الإضافة بعد Explorer والحذف |
| `src/icon.rs` | رسم الأيقونة الحيّة بـ Direct2D وDirectWrite |
| `src/sound.rs` | النغمة المولَّدة في الذاكرة، مع بديل صوت Windows |
| `src/log.rs` | سجل مختوم بالوقت في `%APPDATA%\TickTray\TickTray.log` |
| `build.rs` | تضمين الأيقونة وVERSIONINFO وmanifest عبر `rc.exe` |

## الترخيص

مرخّص بموجب [MIT](LICENSE): يمكنك استخدامه وتعديله ومشاركته بحرية.

## الوسوم

`#TickTray` `#Timer` `#CountdownTimer` `#SystemTray` `#Windows` `#Windows11` `#Rust` `#Productivity` `#Pomodoro` `#Arabic` `#RTL` `#عداد` `#مؤقت` `#الإنتاجية` `#أدوات_ويندوز`

</div>
