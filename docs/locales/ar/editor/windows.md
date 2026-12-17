# Windows

تحظى إصدارات Windows بدعم المجتمع.

## المتطلبات

- **نظام التشغيل:** Windows 10 أو أحدث (x86-64).
- **وحدة معالجة الرسوميات:** وحدة معالجة رسوميات NVIDIA (من معمارية Turing إلى Blackwell؛ وقد تعمل بطاقات GTX 900+) مع برامج تشغيل NVIDIA محدّثة.
- **مدير الحزم:** [WinGet](https://aka.ms/getwinget) (مضمّن مع Windows App Installer).

## التثبيت باستخدام WinGet

شغّل النص البرمجي للإعداد في PowerShell لتسجيل مصدر Shrimply في WinGet وتثبيت Shrimply Dev:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

وافق على مطالبة المسؤول عند التثبيت لأول مرة باستخدام حساب Windows نفسه، ثم افتح طرفية جديدة لاستخدام `shrimply`.

للتحديث إلى أحدث إصدار:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
```

### الأرشيف المحمول

بدلاً من ذلك، نزّل أرشيف Windows بامتداد `.zip` من [إصدارات GitHub](https://github.com/soirihiroka/shrimply/releases)، وفك ضغطه، ثم شغّل `shrimply.exe`.
