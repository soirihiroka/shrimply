# آلية العمل

يستضيف `shrimply-project-server` مشاريع Shrimply المشتركة، وسجل المراجعات، والوسائط المعنونة بالمحتوى، وجلسات الالتقاط المباشر عبر gRPC على HTTP/2 (البروتوكول 6، المنفذ الافتراضي `27486`).

- يُبلغ **`GET /v1`** عن إصدار البروتوكول، وإصدار البناء، ومراجعة Git، واسم الخادم للتحقق من التوافق قبل تسجيل الدخول.
- يُعلن **اكتشاف الشبكة المحلية (LAN)** عن `_shrimply._tcp.local.` عبر DNS-SD على العناوين غير الاسترجاعية (non-loopback) ما لم يكن `SHRIMPLY_PROJECT_SERVER_DISCOVERY=0`.
- يحفظ **التخزين** البيانات الوصفية والمراجعات والملفات النصية المضمّنة في قاعدة بيانات SQLite واحدة، والوسائط الثنائية المزَال تكرارها في `<database>.blobs/<sha256>` (مع دعم الرفع المجزأ القابل للاستئناف، والقراءة بنطاقات البايت، وقمم الموجات الصوتية المشتركة). ويزيل خيار **مسح ذاكرة التخزين المؤقت** الوسائط المنزّلة محلياً وأصول Ebi.

## المشاريع المشتركة

اختر [خادم المشاريع](install.md) الخاص بك ضمن **الموقع** عند إنشاء مشروع، أو افتح مشروعاً مشتركاً موجوداً من المشغّل. يحتفظ المتعاونون برؤوس تشغيل وتحديدات مستقلة؛ وتُدمج التعديلات غير المتداخلة في أحدث مراجعة، بينما تتطلب التعديلات النشطة اتصالاً بالخادم.

استخدم **حفظ باسم** لتصدير ملف `.shrimp` محلي ومجلد `.media` المجاور له (انقلهما معاً). صيّر مصادر Blender وManim إلى وسائط قبل استيرادها إلى مشروع مشترك. كما يمرّر الخادم بثوث الالتقاط المباشر المشتركة والتسجيلات عن بُعد عبر المضيفين المتصلين عند الطلب.

## سجل الإصدارات

ينشئ كل تعديل منشور مراجعة جديدة. قم بترقية Shrimply وخادم المشاريع معاً. خاطِب مشروعاً مشتركاً في واجهة سطر الأوامر (CLI) باستخدام `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

أزل `--dry-run` لنشر المراجعة المستعادة كرأس جديد (يرفض `--expected-head` الاستعادة إذا وصلت تعديلات أحدث).

## ملفات المشروع النصية

يمكن للمشاريع تضمين نصوص برمجية وبيانات نصية ضمن مسارات حساسة لحالة الأحرف (بحد أقصى 512 ملفاً، و256 KiB لكل ملف، و2 MiB إجمالاً). تمنع عمليات التحقق من الملخصات (digest) الكتابات القديمة من الكتابة فوق التعديلات المتزامنة:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

تحل نصوص Ebi البرمجية المضمّنة عمليات الاستيراد النسبية داخل شجرة ملفات المشروع؛ وتُثبّت أصول HTTP البعيدة التي يجلبها نص Ebi برمجي مشترك على الخادم لجميع المتعاونين.
