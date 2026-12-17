# خادم المشاريع

استضف مشاريع Shrimply المشتركة وسجل المراجعات والوسائط المتزامنة وجلسات الالتقاط
المباشر على جهاز محلي أو بعيد (المنفذ الافتراضي `27486`).

## التشغيل باستخدام Docker Compose

أنشئ ملف `project-server.env` يحتوي على بيانات الاعتماد (يصل هذا الحساب إلى جميع
المشاريع على الخادم):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

احفظ `compose.yaml` بجانب `project-server.env` وابدأ الحاوية بالأمر
`docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

يرتبط هذا الإعداد بالعنوان `127.0.0.1:27486` للوصول المحلي أو عبر وكيل عكسي.
وللوصول المباشر عبر الشبكة المحلية (LAN) مع الاكتشاف التلقائي عبر DNS-SD،
استبدل `ports` بـ `network_mode: host` واضبط `SHRIMPLY_PROJECT_SERVER_NAME` حتى
لا يُعلن Docker عن معرّف الحاوية.

## ربط Shrimply

1. افتح **الإعدادات ← الخوادم ← خوادم المشاريع**، وأضف عنوان URL للخادم (مثل
   `http://127.0.0.1:27486`) وسجّل الدخول، أو نفّذ `shrimply project login` من
   [واجهة سطر الأوامر (CLI)](../editor/cli.md). تجرّب أسماء المضيفين المجردة
   بروتوكول HTTPS أولًا، ثم HTTP على المنفذ `27486`.
2. اختر الخادم ضمن **الموقع** عند إنشاء مشروع جديد، أو افتح مشروعًا مشتركًا
   موجودًا من المشغّل.

خلف الوكيل العكسي، أنهِ اتصال HTTPS ومرّر المسارات `GET /v1` و
`/shrimply.project.v4.ProjectSignIn/*` و
`/shrimply.project.v4.ProjectService/*` عبر HTTP/2 غير مشفّر، مع إزالة أي بادئة
مسار في عنوان URL.

## المشاريع المشتركة وسجل الإصدارات

يحتفظ المتعاونون بمؤشرات تشغيل وتحديدات مستقلة. وتُدمج التعديلات غير المتداخلة
في أحدث مراجعة تلقائيًا؛ ويتطلب التحرير النشط اتصالًا بالخادم.

- استخدم **حفظ باسم** لتصدير ملف `.shrimp` مستقل ومجلد `.media` المجاور له
  (انقل كليهما معًا).
- صيّر مشاهد [Blender](../editor/integrations/blender.md) و
  [Manim](../editor/integrations/manim.md) إلى ملفات وسائط قبل إضافتها إلى مشروع
  مشترك.
- يزيل **الإعدادات ← ذاكرة التخزين المؤقت ← مسح** الوسائط المنزّلة محليًا وأصول
  Ebi البعيدة المثبّتة دون التأثير في تخزين الخادم.

### سجل الإصدارات عبر CLI

قم بترقية Shrimply وخادم المشاريع معًا. أشِر إلى مشروع مشترك في سطر الأوامر
بالصيغة `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

احذف `--dry-run` لنشر المراجعة المستعادة كأحدث مراجعة رئيسية (يُلغي
`--expected-head` العملية إذا وصلت تعديلات أحدث في هذه الأثناء).

### ملفات المشروع النصية المضمّنة

يمكن للمشاريع تضمين نصوص برمجية وبيانات نصية ضمن مسارات حساسة لحالة الأحرف:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

تُحلّ استيرادات نصوص Ebi المضمّنة النسبية داخل شجرة ملفات المشروع، وتُثبّت أصول
HTTP البعيدة التي يجلبها نص Ebi مشترك على الخادم لجميع المتعاونين.

## التخزين والإعدادات والترقيات

تخزّن الحاوية `/data/projects.sqlite` إلى جانب `/data/projects.sqlite.blobs/`.
ولربط مجلدات المضيف مباشرةً بدلًا من وحدة تخزين مسمّاة، اجعلها قابلة للكتابة
بواسطة معرّف المستخدم والمجموعة UID/GID `10001` (على سبيل المثال،
`sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) وركّبها على `/data`.
أوقف الخادم قبل نسخ كلا المسارين احتياطيًا أو نقلهما معًا.

### متغيرات البيئة وواجهة سطر الأوامر

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

القيمة الافتراضية لـ `LISTEN_ADDRESS` هي `0.0.0.0:27486`؛ والقيمة الافتراضية لـ
`DATABASE_PATH` هي `/data/projects.sqlite` في Docker (يطبع `--version` و
`--build-info` بيانات الإصدار الوصفية ثم يخرجان).

| المتغير | مطلوب | الافتراضي | الوصف |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | نعم | لا يوجد | اسم مستخدم تسجيل الدخول (غير فارغ، دون `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | نعم | لا يوجد | كلمة مرور تسجيل الدخول (غير فارغة). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | لا | اسم المضيف | اسم العرض للفهرس واكتشاف الشبكة المحلية (بحد أقصى 80 حرفًا). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | لا | مفعّل (لغير عنوان الاسترجاع المحلي) | اضبطه على `0` لتعطيل اكتشاف DNS-SD على الشبكة المحلية (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | لا | معطّل | مسار مقبس Unix من `packaging/project-server-maintenance.py` لإعادة التشغيل والترقية عن بُعد. |
| `SHRIMPLY_BUILD_GIT_HASH` | لا | لا يوجد | بصمة إيداع SHA من 40 حرفًا مطلوبة للتحقق من الصيانة عن بُعد. |

### إعادة التشغيل والترقية عن بُعد

على مضيف Linux يشغّل Docker Compose، شغّل مدير الصيانة بجانب Compose:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

اربط `./project-server-maintenance:/maintenance` داخل الحاوية (ركّب المجلد وليس
ملف المقبس نفسه)، واضبط
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`، ومرّر
`/shrimply.project.maintenance.v1.ProjectMaintenance/*` إذا كنت تستخدم وكيلًا
عكسيًا.

| الخيار | الافتراضي | الوصف |
| --- | --- | --- |
| `--compose-file` | مطلوب | مسار ملف `compose.yaml`. |
| `--socket` | مطلوب | مسار المضيف لمقبس Unix. |
| `--service` | `shrimply-project-server` | اسم خدمة Compose. |
| `--server-uid` | `10001` | معرّف المستخدم (UID) على المضيف المسموح له بالاتصال بالمقبس. |
| `--pull` | معطّل | التحقق من السجل كل 5 دقائق بحثًا عن ترقيات (وإلا يفحص الصورة المحلية كل 15 ثانية لإعادة التشغيل). |
