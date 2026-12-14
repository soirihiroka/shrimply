# تراخيص خادم الحوسبة

خادم الحوسبة نفسه مرخّص بموجب رخصة GNU Affero General Public License، الإصدار 3 أو أحدث. راجع [compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE).

يعتمد تسريع وحدة معالجة الرسوميات على [مجموعة أدوات CUDA وبرنامج تشغيل العرض](https://docs.nvidia.com/cuda/eula/) من NVIDIA. كما يقوم الخادم بتنزيل أوزان نماذج تابعة لجهات خارجية عند الطلب. تحتفظ هذه الأوزان بشروط ترخيصها الخاصة ولا يشملها ترخيص AGPL الخاص بالخادم.

## تراخيص النماذج المقيّدة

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

## النماذج المجمّعة والإشعارات الأخرى

تُتتبّع أوزان النماذج والتبعيات الإضافية — بما في ذلك SAM 2.1 (Apache 2.0)، وPP-OCRv6 Small (Apache 2.0)، وCOLMAP (BSD 3-Clause)، وVGGT-SLAM (BSD 2-Clause)، وSALAD (GPLv3)، وWan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers)، و[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) — في [compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).
