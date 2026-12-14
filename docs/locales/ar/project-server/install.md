# تثبيت خادم المشاريع

## التشغيل باستخدام Docker

أنشئ ملف `project-server.env` متضمناً بيانات الاعتماد (يصل هذا الحساب إلى جميع المشاريع على الخادم):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

احفظ ملف `compose.yaml` بجانب `project-server.env` وشغّله عبر `docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:dev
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

يرتبط هذا بالعنوان `127.0.0.1:27486` للاستخدام المحلي أو عبر وكيل عكسي (reverse proxy). وللوصول المباشر عبر الشبكة المحلية (LAN) مع اكتشاف DNS-SD، استبدل `ports` بـ `network_mode: host` واضبط `SHRIMPLY_PROJECT_SERVER_NAME` حتى لا يبلغ Docker عن معرّف الحاوية.

## التخزين

يخزّن الخادم `/data/projects.sqlite` (البيانات الوصفية والنصوص المضمّنة) إلى جانب `/data/projects.sqlite.blobs/` (الوسائط المعنونة بالمحتوى، والمشتق مسارها بإضافة `.blobs` إلى مسار قاعدة البيانات).

لربط أدلة المضيف (bind-mount) بدلاً من وحدة تخزين مسماة، اجعلها قابلة للكتابة من قبل UID/GID الخاص بالحاوية `10001` (مثلاً `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) واربطها عند `/data` (ويمكن اختيارياً ربط قرص ثانٍ عند `/data/projects.sqlite.blobs`). أوقف الخادم قبل إجراء النسخ الاحتياطي أو نقل كلا المسارين معاً.

## الإعدادات

### متغيرات البيئة

| المتغير | مطلوب | القيمة الافتراضية | الوصف |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | نعم | — | اسم مستخدم تسجيل الدخول (غير فارغ، ودون `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | نعم | — | كلمة مرور تسجيل الدخول (غير فارغة). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | لا | اسم المضيف | اسم العرض الخاص بـ `GET /v1` والفهرس واكتشاف الشبكة المحلية (80 حرفاً كحد أقصى). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | لا | مفعّل (على غير loopback) | اضبطه على `0` لتعطيل DNS-SD على الشبكة المحلية (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | لا | معطّل | مسار مقبس Unix من `packaging/project-server-maintenance.py` لإعادة التشغيل والترقية عن بُعد. |
| `SHRIMPLY_BUILD_GIT_HASH` | لا | — | تجزئة SHA للإيداع مكونة من 40 حرفاً يُبلّغ عنها عبر `GET /v1` و`--build-info` (مطلوبة للصيانة عن بُعد). |

### وسائط سطر الأوامر

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- القيمة الافتراضية لـ `LISTEN_ADDRESS` هي `0.0.0.0:27486`.
- القيمة الافتراضية لـ `DATABASE_PATH` هي `/data/projects.sqlite` في Docker.
- يطبع `--version` و`--build-info` البيانات الوصفية للإصدار والبروتوكول ثم يخرجان.

## الاتصال من Shrimply

1. أضف عنوان URL للخادم (مثل `http://127.0.0.1:27486`) في **الإعدادات ← الخوادم ← خوادم المشاريع** وسجّل الدخول (أو استخدم `shrimply project login`). تحاول أسماء المضيفين المجردة استخدام HTTPS أولاً، ثم HTTP على المنفذ `27486`.
2. [أنشئ مشروعاً مشتركاً أو افتحه](index.md#shared-projects) من المشغّل.

خلف وكيل عكسي، أنهِ اتصال HTTPS ومرّر `GET /v1` و`/shrimply.project.v4.ProjectSignIn/*` و`/shrimply.project.v4.ProjectService/*` عبر HTTP/2 غير مشفر (مع إزالة أي بادئة مسار URL).

## إعادة التشغيل والترقية عن بُعد

على مضيف Linux يعمل بـ Docker Compose، شغّل مدير الصيانة:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

اربط المجلد `./project-server-maintenance:/maintenance` داخل الحاوية (وليس ملف المقبس نفسه)، واضبط `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`، ومرّر `/shrimply.project.maintenance.v1.ProjectMaintenance/*` إذا كنت تستخدم وكيلاً عكسياً.

| الخيار | القيمة الافتراضية | الوصف |
| --- | --- | --- |
| `--compose-file` | مطلوب | المسار إلى `compose.yaml`. |
| `--socket` | مطلوب | مسار المضيف لمقبس Unix. |
| `--service` | `shrimply-project-server` | اسم خدمة Compose. |
| `--server-uid` | `10001` | معرّف UID في المضيف المسموح له بالاتصال بالمقبس. |
| `--pull` | معطّل | التحقق من السجل كل 5 دقائق بحثاً عن ترقيات (وإلا يتحقق من الصورة المحلية كل 15 ثانية لإعادة التشغيل). |
