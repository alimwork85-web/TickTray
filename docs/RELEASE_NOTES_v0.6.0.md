# TickTray v0.6.0

Adds built-in Pomodoro cycles, reproducible Rust builds, safer CI signing cleanup, and expanded test coverage. Still one portable Rust `TickTray.exe` by Ali Alhumedi with only `windows` and `serde_json`.

## What's new

- **Pomodoro cycles (25/5)**: start a 4-cycle Pomodoro session directly from the tray menu (25 min focus, 5 min short breaks, 15 min long break after cycle 4). Advance to the next phase from the tray menu, the completion pill's primary button, or by clicking the Windows notification. Persists across restarts and integrates with Undo when replacing an active timer.
- **Reproducible builds**: pinned the Rust toolchain version in `rust-toolchain.toml` and removed `rustup update stable` from the release workflow.
- **Safer CI signing**: temporary `sign.pfx` cleanup in `.github/workflows/release.yml` now runs inside `try/finally`.
- **Expanded unit tests**: added unit tests for `card.rs`, `menu.rs`, `main.rs`, and Pomodoro state/config persistence.

## Upgrade

An existing `%APPDATA%\TickTray\config.json` from earlier versions is read as is, including a running or paused timer.

## SmartScreen

The EXE carries an Authenticode signature (SHA-256, timestamped) with a self-signed certificate by **Ali Alhumedi**, so Windows shows the publisher name but does not trust it by default. SmartScreen may warn on first run: click "More info", then "Run anyway".

---

<div dir="rtl">

# TickTray v0.6.0

يضيف دورات بومودورو مدمجة، وقابلية تكرار البناء، وتنظيفًا آمنًا لملف التوقيع في النشر، وتغطية اختبارات أوسع. ما يزال ملف `TickTray.exe` واحدًا محمولًا بلغة Rust من تطوير Ali Alhumedi بمكتبتين فقط هما `windows` و`serde_json`.

## الجديد

- **دورات بومودورو (25/5)**: ابدأ جلسة بومودورو من 4 دورات مباشرة من القائمة (25 دقيقة تركيز، 5 دقائق استراحة قصيرة، و15 دقيقة استراحة طويلة بعد الدورة الرابعة). انتقل للمرحلة التالية من القائمة أو الزر الرئيسي في بطاقة الانتهاء أو بالنقر على إشعار Windows، مع الحفظ عبر إعادة التشغيل ودعم «تراجع».
- **قابلية تكرار البناء**: تثبيت نسخة Rust في `rust-toolchain.toml` وحذف `rustup update stable` من مسار النشر.
- **توقيع أكثر أمانًا**: حذف ملف التوقيع المؤقت `sign.pfx` في `.github/workflows/release.yml` يتم الآن داخل `try/finally`.
- **اختبارات أوسع**: إضافة اختبارات وحدة لملفات `card.rs` و`menu.rs` و`main.rs` ولحالات وإعدادات بومودورو.

## الترقية

يُقرأ ملف `%APPDATA%\TickTray\config.json` من الإصدارات السابقة كما هو، بما فيه مؤقت يعمل أو متوقف مؤقتًا.

## SmartScreen

الملف موقَّع رقمياً (SHA-256 ومختوم بالوقت) بشهادة موقّعة ذاتياً باسم الناشر **Ali Alhumedi**، لذلك تُظهر Windows اسم الناشر لكنها لا تثق بالشهادة تلقائياً. قد يعرض SmartScreen تحذيراً عند أول تشغيل: اختر «مزيد من المعلومات» ثم «تشغيل على أي حال».

</div>

#TickTray #Timer #CountdownTimer #SystemTray #Windows #Windows11 #Rust #Productivity #Pomodoro #Arabic #RTL #Bilingual #مؤقت #عداد #الإنتاجية #أدوات_ويندوز
