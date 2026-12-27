# استيراد

على سطح المكتب، اختر **فتح مشروع**، وحدد ملف مشروع أو خط زمني من محرر فيديو آخر، ثم اختر مكان حفظ مشروع `.shrimp` المحوَّل. راجع أي تحذيرات للتحويل وتحقق من الخط الزمني مقارنةً بالمونتاج الأصلي قبل المتابعة.

## تنسيقات المشاريع والخطوط الزمنية المدعومة

| المحرر أو التنسيق | الملفات المقبولة |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`، وFinal Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`، و`.fcpxmld` (`Info.fcpxml`)، وFinal Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`، و`.drt`، و`.otio`، و`.fcpxml`، و`.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

إذا فتح منتقي الملفات حزمة `.fcpxmld` كمجلد، فحدد `Info.fcpxml` داخلها.

## التعامل مع الوسائط عند الاستيراد

حافظ على الوسائط المشار إليها في المسارات المسجلة في الخط الزمني المصدر (أو في المجلدات النسبية نفسها عند نقل مشروع بين الأجهزة). عند حفظ المشروع، ينسخ Shrimply تدفقات كل مصدر MKV أو WebM مرة واحدة بجوار المشروع دون إعادة ترميز. يُستخدم MP4 إن أمكن وMKV لمقاطع VP8 وغيرها عند الحاجة. يمكنك إعادة ربط الوسائط المفقودة لاحقًا.

لتصيير خط زمني مستورد من الطرفية، افتحه واحفظه بصيغة `.shrimp` في المحرر أولًا؛ راجع [واجهة سطر الأوامر (CLI)](cli.md#render-a-project).
