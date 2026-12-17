# التراخيص

Shrimply برنامج حر مرخص بموجب رخصة GNU General Public License، الإصدار 3 أو أحدث. أما [خادم الحوسبة](servers/compute-server.md) فمرخص بشكل منفصل بموجب رخصة GNU Affero General Public License، الإصدار 3 أو أحدث.

تحمل خلفيات وحدة معالجة الرسوميات (GPU) الاختيارية وبرامج الترميز وأوزان النماذج المنزّلة شروط ترخيصها الخاصة، والتي تسري على تلك المكونات التابعة لأطراف ثالثة ولا تحل محلها رخصة GPL أو AGPL الخاصة بـ Shrimply.

## شروط حزم SDK وبرامج الترميز غير الحرة

| المكون | الشروط |
| --- | --- |
| واجهات NVIDIA GPU | تستخدم الميزات المسرّعة بوحدة معالجة الرسوميات (GPU) حزم NVIDIA التالية: [CUDA Toolkit ومشغل العرض](https://docs.nvidia.com/cuda/eula/)، و[OptiX SDK](https://developer.nvidia.com/designworks/optix/download)، و[Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk)، و[Video Codec SDK](https://developer.nvidia.com/video-codec-sdk). راجع شروط NVIDIA قبل بناء هذه الميزات أو استخدامها. |
| RED R3D وBlackmagic RAW | يخضع عامل الترميز وحزمة IPC لترخيص MIT. وتحتفظ كل حزمة SDK وبيئة تشغيل قابلة لإعادة التوزيع من الجهة الموردة بشروطها الخاصة: [اتفاقية ترخيص RED R3D SDK](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) و[اتفاقية Blackmagic RAW SDK](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). راجع [برامج الترميز غير الحرة](editor/integrations/nonfree-codecs.md) للاطلاع على خطوات الإعداد. |
| FDK AAC | تتضمن إصدارات FDK AAC الاختيارية متطلبات منفصلة للإشعار وتوفر الشيفرة المصدرية وبراءات الاختراع بموجب [رخصة FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). وترتبط عمليات التصدير القياسية في Shrimply بمكتبة Shrimply AAC الحرة بدلاً من ذلك. |

## خادم الحوسبة وأوزان النماذج

خادم الحوسبة نفسه مرخّص بموجب رخصة GNU Affero General Public License، الإصدار 3 أو أحدث ([compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)). وتحتفظ أوزان النماذج المنزّلة التابعة لجهات خارجية باتفاقيات ترخيصها الخاصة:

<a id="minimax-h3-license"></a>

### MiniMax H3

تخضع أوزان توليد الفيديو لـ MiniMax H3 لاتفاقية **MiniMax H3 Community License Agreement**. يقتصر الاستخدام على الإقليم المشمول بالتطبيق (Applicable Territory)، والذي يستثني الاتحاد الأوروبي، والمملكة المتحدة، وكوريا الجنوبية، والولايات المتحدة، مع قيود إضافية على الاستخدام والتوزيع والاستخدام التجاري. اقرأ [ترخيص MiniMax H3 الأصلي](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE) قبل تنزيل النموذج.

<a id="indextts-license"></a>

### IndexTTS

يخضع IndexTTS 2 و2.5 لاتفاقية **bilibili Model Use License Agreement**. اقرأ الاتفاقية قبل تنزيل النماذج:

- [ترخيص IndexTTS الأصلي](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [النسخة المضمّنة في Shrimply](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

تُرخَّص أوزان نموذجي VGGT_SPARK وVGGT-1B بموجب رخصة **Creative Commons Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**.

### النماذج والإشعارات الأخرى

تُدرَج أوزان النماذج والتبعيات الإضافية — بما في ذلك SAM 2.1 (Apache 2.0)، وPP-OCRv6 Small (Apache 2.0)، وCOLMAP (BSD 3-Clause)، وVGGT-SLAM (BSD 2-Clause)، وSALAD (GPLv3)، وWan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers)، و[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) — في [compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).

## الرسوميات والخطوط المضمّنة في Ebi

تُضمِّن Ebi كتالوجات أيقونات وخطوط رياضيات تابعة لجهات خارجية بموجب تراخيص مفتوحة المصدر؛ راجع [تطوير Ebi](ebi/development.md#bundled-artwork-and-fonts) للاطلاع على روابط إشعارات خطوط وأيقونات Microsoft Fluent UI System Icons وGoogle Material Symbols وRaTeX وKaTeX، وراجع [الترخيص الرئيسي](https://github.com/soirihiroka/shrimply/blob/main/LICENSE) و[إشعارات الأطراف الثالثة](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md) في المستودع للاطلاع على الشروط الكاملة.
