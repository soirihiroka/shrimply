# التراخيص

Shrimply برنامج حر مرخص بموجب رخصة GNU General Public License، الإصدار 3 أو أحدث. أما خادم الحوسبة فمرخص بشكل منفصل بموجب رخصة GNU Affero General Public License، الإصدار 3 أو أحدث.

تعتمد بعض الميزات الاختيارية وخلفيات وحدة معالجة الرسوميات (GPU) على حزم SDK أو بيئات تشغيل أو أوزان نماذج من الجهات الموردة ذات شروط ترخيص منفصلة. تسري تلك الشروط على مكونات الطرف الثالث ولا تحل محلها رخصة GPL أو AGPL الخاصة بـ Shrimply.

## شروط حزم SDK وبرامج الترميز غير الحرة

| المكون | الشروط |
| --- | --- |
| واجهات NVIDIA GPU | تستخدم الميزات المسرّعة بوحدة معالجة الرسوميات (GPU) حزم NVIDIA التالية: [CUDA Toolkit ومشغل العرض](https://docs.nvidia.com/cuda/eula/)، و[OptiX SDK](https://developer.nvidia.com/designworks/optix/download)، و[Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk)، و[Video Codec SDK](https://developer.nvidia.com/video-codec-sdk). راجع شروط NVIDIA قبل بناء هذه الميزات أو استخدامها. |
| RED R3D وBlackmagic RAW | يخضع عامل الترميز وحزمة IPC لترخيص MIT. وتحتفظ كل حزمة SDK وبيئة تشغيل قابلة لإعادة التوزيع من الجهة الموردة بشروطها الخاصة: [اتفاقية ترخيص RED R3D SDK](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) و[اتفاقية Blackmagic RAW SDK](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). راجع [برامج الترميز غير الحرة](editor/integrations/nonfree-codecs.md) للاطلاع على خطوات الإعداد. |
| FDK AAC | تتضمن إصدارات FDK AAC الاختيارية متطلبات منفصلة للإشعار وتوفر الشيفرة المصدرية وبراءات الاختراع بموجب [رخصة FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). وترتبط عمليات التصدير القياسية في Shrimply بمكتبة Shrimply AAC الحرة بدلاً من ذلك. |

## تراخيص المكونات الأخرى

- **خادم الحوسبة:** يغطي [تراخيص خادم الحوسبة](compute-server/licenses.md) رخصة AGPLv3، وMiniMax H3، وIndexTTS، وVGGT-1B، وغيرها من أوزان النماذج المنزّلة.
- **Ebi:** يغطي [الرسوميات والخطوط المضمّنة](ebi/development.md#bundled-artwork-and-fonts) أيقونات Microsoft Fluent UI System Icons، وGoogle Material Symbols، وRaTeX، وخطوط الرياضيات KaTeX.

راجع [الترخيص الرئيسي](https://github.com/soirihiroka/shrimply/blob/main/LICENSE)، و[ترخيص خادم الحوسبة](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)، و[إشعارات الأطراف الثالثة](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md) في المستودع للاطلاع على الشروط الكاملة.
