# استيراد

على سطح المكتب، اختر **فتح مشروع** وحدد ملف مشروع أو خط زمني، ثم اختر مكان حفظ مشروع `.shrimp` المحوَّل. تحقق من تحذيرات الاستيراد وقارن المونتاج المحوَّل بالأصل قبل المتابعة.

## تنسيقات المشاريع المدعومة

| المحرر أو التنسيق | الملفات |
| --- | --- |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`، وFinal Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`، و`.fcpxmld` (`Info.fcpxml`)، وFinal Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`، و`.drt`، و`.otio`، و`.fcpxml`، و`.xml` |

إذا أظهر منتقي الملفات حزمة `.fcpxmld` كمجلد، فافتح `Info.fcpxml` داخلها.

## التعامل مع الوسائط عند الاستيراد

حافظ على توفر الوسائط المشار إليها في المسارات الموجودة في الخط الزمني المصدر. يكتب حفظ المشروع المستورد وسائط MKV وWebM المعاد تغليفها بصيغة MP4 بجانب ملف `.shrimp` الجديد. تشترك المقاطع التي تتشارك في مصدر واحد في ملف MP4 واحد. أعد ربط ملفات MKV أو WebM المفقودة قبل الاستيراد. تبقى الملفات المفقودة الأخرى مرتبطة لإعادة ربطها في Shrimply.

لتصيير خط زمني مستورد من الطرفية، افتحه واحفظه بصيغة `.shrimp` في المحرر أولًا. راجع [واجهة سطر الأوامر (CLI)](cli.md#render-a-project).
