# واجهة سطر الأوامر (CLI)

على سطح المكتب، اختر **تثبيت** ضمن **الإعدادات ← التكاملات ← سطر الأوامر** لإضافة `shrimply` و`ebi` إلى `PATH` (أعد فتح الطرفية بعد ذلك). يشغّل رابط `ebi` [واجهة سطر أوامر Ebi](../ebi/cli.md) عبر الملف التنفيذي نفسه.

## البحث عن أمر

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

استخدم `--project PATH` لتحديد مشروع و`--dry-run` لمعاينة التعديلات المدعومة.

## المشاريع والجلسات النشطة

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

يُرجع كلا الأمرين قيمة `target` يمكنك تمريرها إلى `--project` أو تعيينها عبر `SHRIMPLY_PROJECT` (مسار `.shrimp` محلي أو `SERVER_URL#PROJECT_UUID`). عيّن `SHRIMPLY_CLIP` إلى معرّف UUID الخاص بمقطع من `clips list` لتجنب تكرار هدف المقطع. تتجاوز الرايات الصريحة الإعدادات الافتراضية للبيئة.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## تصيير مشروع

صيّر مشروع `.shrimp` دون فتح المحرر (إذا كانت هناك جلسة نشطة، يستخدم التصيير لقطتها الحالية):

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

استورد [الخطوط الزمنية الخارجية](interchange.md) واحفظها بصيغة `.shrimp` في المحرر أولًا. يجب أن تكون مصادر Blender وManim معتمدة مسبقًا في **الإعدادات ← المصادر الموثوقة**.

## قياس أداء التشغيل

- يقرأ `shrimply player performance --project project.shrimp` أزمنة المتوسط المتحرك وP95 وP99 (بالنانوثانية) من جلسة محرر مفتوحة.
- يشغّل `shrimply player benchmark --project project.shrimp --frames 120` تمريرات باردة ودافئة دون واجهة رسومية على عامل المعاينة الأصيل، ويُبلغ عن الإنتاجية، وزمن الاستجابة، والتحليل التفصيلي للأداء لكل مرحلة.
