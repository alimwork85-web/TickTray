# TickTray v0.5.0

A feature and reliability release focused on clearer visual feedback, faster timer switching, and safer persistence. Still one portable Rust `TickTray.exe` with only `windows` and `serde_json`.

## What's new

- **Talking tray icon**: calm slate icon with a `||` glyph when paused, amber seconds countdown (`:ss` with a dashed ring) during the last minute, and a 12-second gentle completion pulse that settles into a crisp check badge — never relying on color alone.
- **Hover card**: hovering the tray icon shows a non-focus-stealing card with a large smoothly depleting ring, remaining time, timer name, and end time (`Ends 14:30`), keeping tooltip text for screen readers and falling back automatically if needed.
- **Clearer completion pill**: enters with a completing ring and drawn checkmark animation, then shows and updates how long ago the timer finished (`Finished 3 min ago`).
- **Live preview while typing**: the New Timer card previews `Ends 14:30, in 25 min` (explicitly noting `tomorrow` when a clock time has passed), with proper Arabic plural forms and Western digits (0-9).
- **Motion inside cards**: the tab selection pill glides smoothly between tabs, and invalid fields shake briefly with a red outline.
- **Recent timers in the menu**: your last 3 distinct timers (name and duration) start with one click and persist locally in `config.json` (names are never written to the log).

## Reliability & build fixes

- First click or `Ctrl+Alt+T` when finished dismisses the alert only (the next click starts a timer), and Cancel works in Finished state.
- Snooze, `+5 min`, and restarts preserve the timer name.
- Replacing an active timer shows a brief non-focus-stealing Undo banner.
- Corrupt `config.json` files are moved aside without clobbering earlier backups, and locked/unreadable files are never overwritten.
- Autostart updates stale EXE paths when already enabled without enabling itself for other users.
- Dragged cards stay put during animations; DPI-aware tray icon sizing refreshes on display/DPI changes; a taken `Ctrl+Alt+T` hotkey is noted quietly in Settings.
- CI runs `cargo test --locked` before building.

## Upgrade

An existing `%APPDATA%\TickTray\config.json` from v0.3.4 or v0.4.1 is read as is, including a running or paused timer.

## SmartScreen

The EXE carries an Authenticode signature (SHA-256, timestamped) with a self-signed certificate, so Windows shows the publisher name but does not trust it by default. SmartScreen may warn on first run: click "More info", then "Run anyway".

---

<div dir="rtl">

# TickTray v0.5.0

إصدار يركّز على وضوح الإشارات البصرية وسرعة التنقل بين المؤقتات وموثوقية الحفظ. ما يزال ملف `TickTray.exe` واحدًا محمولًا بلغة Rust بمكتبتين فقط هما `windows` و`serde_json`.

## الجديد

- **أيقونة تتكلم**: مظهر هادئ مع علامة الإيقاف `||` عند التوقف المؤقت، وعدّ الثواني في آخر دقيقة بلون كهرماني (`:ss` مع حلقة متقطعة)، ونبض هادئ لمدة 12 ثانية عند الانتهاء ثم ثبات على شارة صح واضحة — دون الاعتماد على اللون وحده.
- **بطاقة عند التمرير**: عند تمرير المؤشر فوق الأيقونة تظهر بطاقة لا تسرق التركيز بحلقة كبيرة تتناقص بسلاسة مع المتبقي والاسم و«ينتهي 14:30»، مع إبقاء نص التلميح لقارئات الشاشة والتراجع التلقائي عند الحاجة.
- **لوحة انتهاء أوضح**: تدخل بحركة مع حلقة تكتمل وعلامة صح تُرسم، ثم تعرض «انتهى قبل 3 دقائق» وتحدّثه تلقائيًا.
- **معاينة حية أثناء الكتابة**: تعرض بطاقة «مؤقّت جديد» سطرًا حيًا مثل «ينتهي 14:30، بعد 25 دقيقة» مع ذكر «غدًا» بوضوح حين تكون الساعة قد مضت، وبصيغ الجمع العربية وأرقام غربية (0-9).
- **حركة داخل البطاقات**: ينزلق لون الاختيار بسلاسة بين التبويبين، ويهتز الحقل اهتزازة قصيرة عند الخطأ.
- **أوقاتك في القائمة**: آخر 3 مؤقتات مختلفة باسمها ومدتها تبدأ بنقرة واحدة وتُحفظ محليًا في `config.json` دون تسجيل الأسماء في السجل.

## إصلاحات الثبات والبناء

- النقرة الأولى أو `Ctrl+Alt+T` عند الانتهاء تُسكت التنبيه فقط (والنقرة التالية تبدأ مؤقتًا جديدًا)، وخيار «إلغاء العداد» يعمل عند الانتهاء.
- التأجيل و`+5 دقائق` وإعادة التشغيل تحافظ على اسم المؤقت.
- استبدال مؤقت عامل يعرض لوحة «تراجع» قصيرة لا تسرق التركيز.
- ملف `config.json` التالف يُنقل جانبًا باسم غير ماحق، ولا يُكتب فوق الملف المقفل أو غير المقروء.
- مسار التشغيل مع Windows يُصحّح تلقائيًا إن كان مفعّلًا دون تفعيله لمن لم يفعّله.
- البطاقة المسحوبة لا تقفز أثناء الحركة؛ حجم أيقونة الصينية يتكيّف مع تغيّر DPI؛ والتنبيه لحجز `Ctrl+Alt+T` يظهر بهدوء في الإعدادات.
- تشغيل `cargo test --locked` قبل البناء في مسار النشر.

## الترقية

يُقرأ ملف `%APPDATA%\TickTray\config.json` الموجود من v0.3.4 أو v0.4.1 كما هو، بما فيه مؤقت يعمل أو متوقف مؤقتًا.

## SmartScreen

الملف موقَّع رقمياً (SHA-256 ومختوم بالوقت) بشهادة موقّعة ذاتياً، لذلك تُظهر Windows اسم الناشر لكنها لا تثق بالشهادة تلقائياً. قد يعرض SmartScreen تحذيراً عند أول تشغيل: اختر «مزيد من المعلومات» ثم «تشغيل على أي حال».

</div>

#TickTray #Timer #CountdownTimer #SystemTray #Windows #Windows11 #Rust #Productivity #Pomodoro #Arabic #RTL #Bilingual #مؤقت #عداد #الإنتاجية #أدوات_ويندوز
