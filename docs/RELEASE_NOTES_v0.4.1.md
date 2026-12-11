# TickTray v0.4.1

A full rewrite in Rust (edition 2024) with only two crates, `windows` and `serde_json`: no Python or Qt at run time, and one portable `TickTray.exe`.

## What changed

- The live tray icon is drawn with Direct2D: the remaining minutes inside a progress ring, with the time in the tooltip.
- The tray menu follows the light/dark theme and runs right-to-left in Arabic, with a Quick times submenu (5/10/25/45).
- The New Timer card has Duration and Until tabs, an optional name up to 40 characters, and a clock time such as `14:30` typed in Duration starts an until-timer; a time already past today means tomorrow.
- The Settings card keeps the v0.3.4 look: default, snooze and maximum minutes, sound, start with Windows, and Arabic | English.
- Cards scroll on short screens while Save/Start stay visible; Tab reaches every field, toggle, the language switch and button: Space toggles, the arrows move the language switch, Enter and Esc work in the cards.
- The completion pill appears above the taskbar with Snooze and Stop. It never takes the focus, so it shows during full-screen work and while Focus Assist is on. A silent Windows notification appears too; clicking it snoozes.
- The chime is generated in memory with no sound files, repeats until Snooze or Stop, stops by itself after 60 seconds, and falls back to Windows' `Alarm01.wav`.
- Ctrl+Alt+T, single instance, start with Windows, resync after sleep, re-adding the icon after an Explorer restart, and per-monitor DPI are all kept.
- Western digits (0-9) are used everywhere, also in Arabic; Arabic-Indic and Persian digits typed in a field turn into 0-9 as you type.
- The log is in `%APPDATA%\TickTray\TickTray.log`, and TickTray shows a clear message if it cannot start or hits an unexpected error.

## Upgrade

An existing `%APPDATA%\TickTray\config.json` from v0.3.4 is read as is, including a running or paused timer. The Python v0.3.4 source stays available under the tag `v0.3.4`.

## Size

The release EXE is about 320 KB (319.5 KB); v0.3.4 was about 26 MB.

## SmartScreen

The EXE carries an Authenticode signature (SHA-256, timestamped) with a self-signed certificate, so Windows shows the publisher name but does not trust it by default. SmartScreen may warn on first run: click "More info", then "Run anyway".

---

<div dir="rtl">

# TickTray v0.4.1

إعادة كتابة كاملة بـ Rust (إصدار 2024) بمكتبتين فقط، `windows` و`serde_json`: بلا Python أو Qt عند التشغيل، وملف `TickTray.exe` محمول واحد.

## ما الذي تغيّر

- تُرسم أيقونة منطقة الإشعارات الحيّة بـ Direct2D: الدقائق المتبقية داخل حلقة تقدّم، والوقت في التلميح.
- تتبع قائمة منطقة الإشعارات الوضع الفاتح أو الداكن وتعمل من اليمين إلى اليسار في العربية، وفيها قائمة فرعية «أوقات سريعة» (5/10/25/45).
- بطاقة «مؤقّت جديد» فيها تبويبا «مدة» و«حتى الساعة»، واسم اختياري حتى 40 حرفاً، ووقت مثل `14:30` تكتبه في «مدة» فيبدأ مؤقتاً حتى الساعة؛ وإن كان الوقت قد مضى اليوم فسيحسبه للغد.
- تحتفظ بطاقة الإعدادات بمظهر v0.3.4: المدة الافتراضية ومدة التأجيل والحد الأقصى، والصوت، والتشغيل مع Windows، والعربية | English.
- تُمرَّر البطاقات على الشاشات القصيرة مع بقاء «حفظ» و«ابدأ» ظاهرين، ويصل Tab إلى كل حقل ومفتاح ومبدّل اللغة وزر: المسافة تبدّل المفتاح، والأسهم تحرّك مبدّل اللغة، وEnter وEsc يعملان في البطاقات.
- تظهر بطاقة الانتهاء فوق شريط المهام وفيها «تأجيل» و«إيقاف». لا تسحب التركيز أبداً، لذلك تظهر أثناء العمل بملء الشاشة ومع «تركيز المساعدة». ويظهر إشعار Windows صامت أيضاً؛ والنقر عليه يؤجّل.
- تُولَّد النغمة في الذاكرة بلا ملفات صوت، وتتكرر حتى التأجيل أو الإيقاف، وتتوقف وحدها بعد 60 ثانية، وبديلها `Alarm01.wav` من Windows.
- يبقى Ctrl+Alt+T، والنسخة الواحدة، والتشغيل مع Windows، وإعادة ضبط الوقت بعد النوم، وإعادة إضافة الأيقونة بعد إعادة تشغيل Explorer، ودقة كل شاشة.
- تُستعمل الأرقام الغربية (0-9) في كل مكان، حتى في العربية، والأرقام العربية-الهندية والفارسية المكتوبة في أي حقل تتحول إلى 0-9 أثناء الكتابة.
- السجل في `%APPDATA%\TickTray\TickTray.log`، ويعرض TickTray رسالة واضحة إذا تعذّر تشغيله أو حدث خطأ غير متوقع.

## الترقية

يُقرأ ملف `%APPDATA%\TickTray\config.json` الموجود من v0.3.4 كما هو، بما فيه مؤقت يعمل أو متوقف مؤقتاً. ومصدر نسخة Python v0.3.4 باقٍ تحت الوسم `v0.3.4`.

## الحجم

ملف الإصدار بنحو 320 KB (319.5 KB)؛ وكانت v0.3.4 بنحو 26 MB.

## SmartScreen

الملف موقَّع رقمياً (SHA-256 ومختوم بالوقت) بشهادة موقّعة ذاتياً، لذلك تُظهر Windows اسم الناشر لكنها لا تثق بالشهادة تلقائياً. قد يعرض SmartScreen تحذيراً عند أول تشغيل: اختر «مزيد من المعلومات» ثم «تشغيل على أي حال».

</div>

#TickTray #Timer #CountdownTimer #SystemTray #Windows #Windows11 #Rust #Productivity #Pomodoro #Arabic #RTL #Bilingual #مؤقت #عداد #الإنتاجية #أدوات_ويندوز
