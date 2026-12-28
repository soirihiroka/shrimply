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

يُرجع كلا الأمرين `target` يمكنك تمريره إلى `--project` أو تعيينه عبر `SHRIMPLY_PROJECT` (مسار `.shrimplydb` محلي أو `SERVER_URL#PROJECT_UUID`). عيّن `SHRIMPLY_CLIP` إلى معرّف UUID لمقطع من `clips list` لتجنب تكرار هدف المقطع. تتجاوز الرايات الصريحة القيم الافتراضية للبيئة.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

لمشروع سطح مكتب جديد، اختر مسار قاعدة بيانات غير مستخدم. افتح لقطة `.shrimp` موجودة لاستيراد نسخة جديدة. احذف `--destination` لاستخدام اسم ملف غير مستخدم بجانب اللقطة.

```console
$ shrimply --project demo.shrimplydb project create --name Demo
$ shrimply --project demo.shrimplydb project export --destination demo.shrimp
$ shrimply --project demo.shrimp project open --destination review.shrimplydb
$ shrimply --project review.shrimplydb project history list --grouped
$ shrimply --project review.shrimplydb project history checkout --revision 0
```

استخدم `target` المُرجع كوسيط `--project` التالي لتحرير تلك النسخة المستخرجة. يتبع مسار قاعدة البيانات المجرد الفرع الافتراضي. تستخدم المشاريع المحلية والمشتركة [أوامر السجل](../servers/project-server.md#cli-version-history) نفسها.

## تصيير مشروع

صيّر مشروع `.shrimplydb` دون فتح المحرر (في حال وجود جلسة نشطة، يستخدم التصيير لقطتها الحالية):

```console
$ shrimply render --project project.shrimplydb -o video.mp4
$ shrimply render --help
```

استورد [الخطوط الزمنية الخارجية](interchange.md) واحفظها بصيغة `.shrimplydb` في المحرر أولاً. يجب أن تكون مصادر Blender وManim معتمدة مسبقاً في **الإعدادات ← المصادر الموثوقة**.

## قياس أداء التشغيل

- يقرأ `shrimply player performance --project project.shrimplydb` أوقات المتوسط المتحرك وP95 وP99 (بالنانوثانية) من جلسة محرر مفتوحة.
- يقيس `shrimply player benchmark --project project.shrimplydb --frames 120` عامل المعاينة وحده، ويبلّغ عن الإنتاجية وزمن الاستجابة وتوصيف كل مرحلة. أضف `--replays 1` لتشغيل أولي وتكرار واحد بمعدل إطارات المشروع قبل تمريرات الإنتاجية. استخدم `--preview-extent '[1280,720]'` لتعيين حدود معاينة العامل.
- يفتح `shrimply player benchmark --project project.shrimplydb --editor --frames 120 --replays 1` نافذة محرر منفصلة، ويشغّل أول 120 إطاراً مرتين، ثم يغلق النافذة ويبلّغ عن النتيجة. يستخدم المحرر حجم المعاينة الفعلي الخاص به.

يقرأ كلا وضعي قياس الأداء المشروع المحفوظ. استخدم `--dry-run` للتحقق من الطلب دون بدء التشغيل، و`--if-revision REVISION` لاشتراط مراجعة محتوى محددة.

أبقِ نافذة قياس الأداء مرئية واترك عناصر التحكم بالتشغيل وحجم النافذة دون تغيير. يتطلب وضع المحرر قاعدة بيانات محلية أو مشروعاً مشتركاً، ويشغّل المحرر بإعدادات الصوت والخط الزمني والمعاينة المعتادة. يبلّغ التشغيل عن حدود المعاينة المطلوبة بالبكسل وأبعاد الإكساء لكل صورة معروضة، ويكون للمعاينة غير المقيدة مدى فارغ (null).

يقابل كل إدخال في `presentations` إطار مشروع مجدولاً واحداً، ويسجل أوقات الطلب واكتمال العامل وعرض النافذة نسبةً إلى بدء التشغيل. يعني العرض أن المحرر أرسل مخزن النافذة المؤقت إلى المؤلف (compositor)، ولا يقيس ذلك المسح الفعلي للشاشة.

- يقيس `latency_ns` الزمن من حد الإطار المجدول على ساعة التشغيل إلى العرض، مع اعتبار مدة الطلب الفعلية حداً أدنى.
- يشمل `missed_frames` الإطارات المتأخرة والمتخطاة وغير المعروضة، ويعطي `max_consecutive_misses` أطول سلسلة متتالية منها.
- يصنف `p95_ns` التمريرة بأكملها، ويُرتّب العرض المفقود بعد كل زمن استجابة مقاس. إذا وضع ذلك المئين الـ 95 ضمن الإطارات المفقودة، تكون النتيجة null.
- يقيس `p95_delivery_interval_ns` الفجوات بين الصور المعروضة المتتالية، وتغطي صفوف التوقيت في `profile` أحدث العينات فقط.
