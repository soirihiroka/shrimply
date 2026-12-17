# Лицензии

Shrimply является свободным программным обеспечением и распространяется под
лицензией GNU General Public License версии 3 или новее. [Сервер вычислений](servers/compute-server.md)
лицензируется отдельно под лицензией GNU Affero General Public License версии 3
или новее.

Дополнительные бэкенды GPU, кодеки и загружаемые веса моделей имеют собственные
условия лицензирования, которые распространяются на эти сторонние компоненты и
не заменяются лицензией GPL или AGPL программы Shrimply.

## Условия несвободных SDK и кодеков

| Компонент | Условия |
| --- | --- |
| Интерфейсы NVIDIA GPU | Функции с GPU-ускорением используют [CUDA Toolkit и драйвер дисплея](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) и [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) от NVIDIA. Ознакомьтесь с условиями NVIDIA перед сборкой или использованием этих функций. |
| RED R3D и Blackmagic RAW | Воркер кодека и крейт IPC распространяются под лицензией MIT. Каждый SDK поставщика и распространяемая среда выполнения сохраняют собственные условия: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) и [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Инструкции по настройке см. в разделе [Несвободные кодеки](editor/integrations/nonfree-codecs.md). |
| FDK AAC | Дополнительные сборки FDK AAC имеют отдельные требования к уведомлениям, доступности исходного кода и патентам согласно [лицензии FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). В стандартных сборках Shrimply для экспорта вместо этого используется свободная библиотека Shrimply AAC. |

## Сервер вычислений и веса моделей

Сам сервер вычислений распространяется под лицензией GNU Affero General Public
License версии 3 или новее
([compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)).
Загружаемые веса сторонних моделей сохраняют собственные лицензионные
соглашения:

<a id="minimax-h3-license"></a>

### MiniMax H3

Веса модели генерации видео MiniMax H3 регулируются соглашением **MiniMax H3
Community License Agreement**. Использование ограничено Применимой территорией
(которая исключает Европейский союз, Великобританию, Южную Корею и США), с
дополнительными ограничениями на использование, распространение и коммерческое
применение. Перед загрузкой модели ознакомьтесь с
[оригинальной лицензией MiniMax H3](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE).

<a id="indextts-license"></a>

### IndexTTS

Модели IndexTTS 2 и 2.5 регулируются соглашением **bilibili Model Use License
Agreement**. Перед загрузкой моделей ознакомьтесь с соглашением:

- [Оригинальная лицензия IndexTTS](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Копия в составе Shrimply](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

Веса моделей VGGT_SPARK и VGGT-1B лицензированы по лицензии **Creative Commons
Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**.

### Прочие модели и уведомления

Дополнительные веса моделей и зависимости — включая SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3) и Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) —
перечислены в
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).

## Встроенная графика и шрифты Ebi

В Ebi включены сторонние каталоги значков и математические шрифты под открытыми
лицензиями; см. раздел [Разработка Ebi](ebi/development.md#bundled-artwork-and-fonts)
со ссылками на уведомления для Microsoft Fluent UI System Icons, Google Material
Symbols, RaTeX и шрифтов KaTeX, а также полные условия в файлах репозитория:
[основная лицензия](https://github.com/soirihiroka/shrimply/blob/main/LICENSE) и
[уведомления о стороннем ПО](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md).
