# Лицензии сервера вычислений

Сам сервер вычислений распространяется под лицензией GNU Affero General Public License версии 3 или более поздней. См. [compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE).

Ускорение на GPU опирается на [CUDA Toolkit и драйвер дисплея](https://docs.nvidia.com/cuda/eula/) от NVIDIA. Сервер также загружает веса сторонних моделей по запросу. Эти веса сохраняют собственные условия лицензирования и не покрываются лицензией AGPL самого сервера.

## Модели с ограниченными лицензиями

<a id="minimax-h3-license"></a>

### MiniMax H3

Веса модели генерации видео MiniMax H3 регулируются соглашением **MiniMax H3 Community License Agreement**. Использование ограничено Применимой территорией (Applicable Territory), которая исключает Европейский союз, Великобританию, Южную Корею и США, с дополнительными ограничениями на использование, распространение и коммерческое применение. Перед загрузкой модели ознакомьтесь с [оригинальной лицензией MiniMax H3](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE).

<a id="indextts-license"></a>

### IndexTTS

Модели IndexTTS 2 и 2.5 регулируются соглашением **bilibili Model Use License Agreement**. Перед загрузкой моделей ознакомьтесь с соглашением:

- [Оригинальная лицензия IndexTTS](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Копия в составе Shrimply](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

Веса моделей VGGT_SPARK и VGGT-1B лицензированы по лицензии **Creative Commons Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**.

## Прочие включённые модели и уведомления

Дополнительные веса моделей и зависимости — включая SAM 2.1 (Apache 2.0), PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause), SALAD (GPLv3) и Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers), [Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) — перечислены в [compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).
