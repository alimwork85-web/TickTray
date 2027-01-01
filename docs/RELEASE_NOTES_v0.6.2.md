# TickTray v0.6.2

A new icon and a clean exit, plus everything from v0.6.0, which had no download of its own. Still one portable Rust `TickTray.exe` by **Ali Alhumedi**.

## What's new

- **New icon**: a countdown ring with a yellow clock hand replaces the check mark. The check now appears only when time is up, so it always means "done".
- **Live tray icon**: while the timer runs, a yellow dot marks where the time left ends.
- **Clean exit**: choosing Quit no longer ends with a hidden crash (0xC000000D, also in v0.5.0) that kept TickTray in memory for a few seconds and could make an immediate restart say it was already running.

## Also new if you come from v0.5.0

- **Pomodoro cycles (25/5)**: start a 4-cycle session from the tray menu (25 min focus, 5 min short breaks, 15 min long break after cycle 4). Move to the next phase from the menu, the completion pill or the Windows notification. The session survives a restart.

## Upgrade

Replace the old `TickTray.exe` with the new one. Your settings in `%APPDATA%\TickTray\config.json` are read as they are.

## SmartScreen

The EXE is signed (SHA-256, timestamped) with a self-signed certificate by **Ali Alhumedi**, so Windows does not trust it by default. SmartScreen may warn on first run: click "More info", then "Run anyway".

---

<div dir="rtl">

# TickTray v0.6.2

أيقونة جديدة وخروج نظيف، ومعهما كل ما في v0.6.0 الذي لم يُنشر له ملف تنزيل. وما زال ملف `TickTray.exe` واحدًا محمولًا بلغة Rust من تطوير **Ali Alhumedi**.

## الجديد

- **أيقونة جديدة**: حلقة عدّ فيها عقرب أصفر مكان علامة الصح. وصارت علامة الصح لا تظهر إلا إذا انتهى الوقت.
- **الأيقونة الحيّة**: في أثناء العدّ تدلّ نقطة صفراء على آخر الوقت المتبقي.
- **خروج نظيف**: كان البرنامج ينهار خفيةً عند الخروج (0xC000000D، وهو في v0.5.0 أيضًا) ويبقى في الذاكرة ثوانيَ، فإن شغّلته فورًا فقد يقول لك إنه يعمل. أُصلح ذلك.

## وجديد أيضًا لمن ينتقل من v0.5.0

- **دورات بومودورو (25/5)**: ابدأ من القائمة جلسة من 4 دورات (25 دقيقة تركيز، و5 دقائق استراحة قصيرة، و15 دقيقة استراحة طويلة بعد الدورة الرابعة). وانتقل إلى المرحلة التالية من القائمة أو بطاقة الانتهاء أو إشعار Windows. وتبقى الجلسة محفوظة بعد إعادة التشغيل.

## الترقية

ضع `TickTray.exe` الجديد مكان القديم. تُقرأ إعداداتك في `%APPDATA%\TickTray\config.json` كما هي.

## SmartScreen

الملف موقَّع (SHA-256 ومختوم بالوقت) بشهادة ذاتية التوقيع باسم **Ali Alhumedi**، فلا تثق بها Windows تلقائيًا. قد يحذّرك SmartScreen عند أول تشغيل: اختر «مزيد من المعلومات» ثم «تشغيل على أي حال».

</div>

#TickTray #Timer #CountdownTimer #SystemTray #Windows #Windows11 #Rust #Productivity #Pomodoro #Arabic #RTL #Bilingual #مؤقت #عداد #الإنتاجية #أدوات_ويندوز
