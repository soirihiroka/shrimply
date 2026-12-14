# تطوير خادم المشاريع

## التشغيل من الشيفرة المصدرية

صدّر [بيانات اعتماد الخادم](install.md#run-with-docker) في الصدفة (shell) وشغّل هذا الأمر من جذر المستودع.

```console
$ make dev-project-server
```

يرتبط الخادم بالعنوان `127.0.0.1:27486` (مع تعطيل اكتشاف الشبكة المحلية على عنوان الاسترجاع loopback) ويخزّن البيانات في `target/project-server-dev.sqlite` و`target/project-server-dev.sqlite.blobs/`. استخدم وحدة تخزين جديدة لمشاريع البروتوكول 6. شغّل `make project-server-check` لفحص شيفرة خادم Rust.

## بناء صورة Docker

ابنِ الحاوية من جذر المستودع. يستخدم الخادم مساحة عمل Cargo وملف قفل خاصين به ضمن `project-server/`.

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

يملأ تمرير `SHRIMPLY_BUILD_GIT_HASH` كلاً من `--build-info` و`GET /v1` حتى تتمكن الصيانة عن بُعد من التحقق من البناء المرحلي. استخدم `shrimply-project:local` كصورة في [ملف Compose أو أمر Docker](install.md#run-with-docker).
