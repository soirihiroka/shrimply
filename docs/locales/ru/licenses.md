# Лицензии

Shrimply является свободным программным обеспечением и распространяется под лицензией GNU General Public License версии 3 или новее. Вычислительный сервер лицензируется отдельно под лицензией GNU Affero General Public License версии 3 или новее.

Некоторые дополнительные функции и бэкенды GPU зависят от SDK поставщиков, сред выполнения или весов моделей с отдельными условиями лицензирования. Эти условия распространяются на сторонние компоненты и не заменяются лицензией GPL или AGPL программы Shrimply.

## Условия несвободных SDK и кодеков

| Компонент | Условия |
| --- | --- |
| Интерфейсы NVIDIA GPU | Функции с GPU-ускорением используют [CUDA Toolkit и драйвер дисплея](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) и [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) от NVIDIA. Ознакомьтесь с условиями NVIDIA перед сборкой или использованием этих функций. |
| RED R3D и Blackmagic RAW | Воркер кодека и крейт IPC распространяются под лицензией MIT. Каждый SDK поставщика и распространяемая среда выполнения сохраняют собственные условия: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) и [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Инструкции по настройке см. в разделе [Несвободные кодеки](editor/integrations/nonfree-codecs.md). |
| FDK AAC | Дополнительные сборки FDK AAC имеют отдельные требования к уведомлениям, доступности исходного кода и патентам согласно [лицензии FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). В стандартных сборках Shrimply для экспорта вместо этого используется свободная библиотека Shrimply AAC. |

## Лицензии других компонентов

- **Вычислительный сервер:** раздел [Лицензии вычислительного сервера](compute-server/licenses.md) охватывает AGPLv3, MiniMax H3, IndexTTS, VGGT-1B и другие загружаемые веса моделей.
- **Ebi:** раздел [Встроенная графика и шрифты](ebi/development.md#bundled-artwork-and-fonts) охватывает Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX и математические шрифты KaTeX.

Полные условия приведены в файлах репозитория:
[основная лицензия](https://github.com/soirihiroka/shrimply/blob/main/LICENSE),
[лицензия вычислительного сервера](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)
и [уведомления о стороннем ПО](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md).
