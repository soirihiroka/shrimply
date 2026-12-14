# Windows

يحظى نظام Windows حاليًا بدعم المجتمع.

## المتطلبات

* **نظام التشغيل**: Windows 10 أو أحدث (x86_64).
* **وحدة معالجة الرسوميات**: وحدة معالجة رسوميات NVIDIA متوافقة (من معمارية Turing إلى Blackwell؛ وقد تعمل بطاقات GTX 900+) مع برامج تشغيل NVIDIA محدّثة.

## التثبيت

### WinGet

شغّل هذا الأمر في PowerShell مع تثبيت [WinGet](https://aka.ms/getwinget).

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

عند الاستخدام لأول مرة، وافق على مطالبة المسؤول باستخدام حساب Windows نفسه. يتحقق [نص الإعداد البرمجي](https://shrimply.pages.dev/install.ps1) من بصمة SHA-256 لشهادة الكتالوج قبل الوثوق بها على هذا الحاسوب وتسجيل مصدر Shrimply. ثم يثبّت WinGet تطبيق Shrimply Dev لحسابك. افتح طرفية جديدة لتشغيل `shrimply`.

لتحديث Shrimply Dev، شغّل

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### ملف ZIP المحمول

نزّل ملف Windows ZIP من [إصدارات GitHub](https://github.com/soirihiroka/shrimply/releases)، وفك ضغطه، ثم شغّل `shrimply.exe`.
