# Windows

تحظى إصدارات Windows بدعم المجتمع.

## المتطلبات

- **نظام التشغيل:** Windows 10 أو أحدث (x86-64).
- **وحدة معالجة الرسوميات:** وحدة معالجة رسوميات NVIDIA (من معمارية Turing إلى Blackwell؛ وقد تعمل بطاقات GTX 900+) مع برامج تشغيل NVIDIA محدّثة.
- **مدير الحزم:** [WinGet](https://aka.ms/getwinget) (مضمّن مع Windows App Installer).

## التثبيت باستخدام WinGet

شغّل نص الإعداد البرمجي في PowerShell لتسجيل مصدر Shrimply WinGet وتثبيت Shrimply Tumbleweed (الإصدارات المتجددة من `main`):

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

لتثبيت Shrimply Dev (إصدارات التطوير النشط من `dev`) إلى جانب Tumbleweed (يوفر الأمر `shrimply-dev`):

```powershell
irm https://shrimply.pages.dev/install-dev.ps1 | iex
```

وافق على مطالبة المسؤول عند التثبيت الأول باستخدام حساب Windows نفسه، ثم افتح طرفية جديدة لاستخدام `shrimply` (أو `shrimply-dev`).

للتحديث إلى أحدث الإصدارات:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### الأرشيف المحمول

بدلاً من ذلك، نزّل أرشيف Windows بصيغة `.zip` (`shrimply-windows-x86_64.zip` لإصدار Tumbleweed أو `shrimply-dev-windows-x86_64.zip` لإصدار Dev) من [إصدارات GitHub](https://github.com/soirihiroka/shrimply/releases)، وفك ضغطه، ثم شغّل `shrimply.exe` لإصدار Tumbleweed أو `shrimply-dev.exe` لإصدار Dev.
