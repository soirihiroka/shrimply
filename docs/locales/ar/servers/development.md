# تطوير الخوادم

شغّل أيًا من الخادمين أو افحصه من جذر المستودع عبر `Makefile`، أو ابنِ صور
حاويات محلية باستخدام Docker.

## خادم المشاريع

### التشغيل من الشيفرة المصدرية

صدّر [بيانات اعتماد الخادم](project-server.md#run-with-docker-compose) في
الصدفة ثم شغّل:

```console
$ make dev-project-server
$ make project-server-check
```

يرتبط `make dev-project-server` بالعنوان `127.0.0.1:27486` (مع تعطيل اكتشاف
الشبكة المحلية على عنوان الاسترجاع المحلي) ويكتب البيانات إلى
`target/project-server-dev.sqlite` و`target/project-server-dev.sqlite.blobs/`.

### بناء صورة Docker

يمتلك خادم المشاريع مساحة عمل Cargo وملف قفل خاصين به داخل `project-server/`.
ابنِ الصورة من جذر المستودع:

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

يملأ تمرير `SHRIMPLY_BUILD_GIT_HASH` بيانات `--build-info` و`GET /v1` حتى تتمكن
[الصيانة عن بُعد](project-server.md#remote-restart-and-upgrade) من التحقق من
الإصدارات المجهّزة.

## خادم الحوسبة

### التشغيل من الشيفرة المصدرية

يتطلب Python 3.14 و`uv`. من جذر المستودع:

```console
$ make dev-compute-server
$ make compute-server-check
```

### بناء صورة Docker

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

مرّر `--build-arg CUDA_VERSION=13.0` لإصدار CUDA 13.0.
