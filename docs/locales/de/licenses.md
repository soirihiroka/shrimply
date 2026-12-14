# Lizenzen

Shrimply ist freie Software, lizenziert unter der GNU General Public License,
Version 3 oder neuer. Der Compute-Server ist separat unter der GNU Affero
General Public License, Version 3 oder neuer, lizenziert.

Einige optionale Funktionen und GPU-Backends hängen von Hersteller-SDKs,
Laufzeitumgebungen oder Modellgewichten mit eigenen Lizenzbedingungen ab. Diese
Bedingungen gelten für die Drittanbieterkomponenten und werden nicht durch die
GPL- oder AGPL-Lizenz von Shrimply ersetzt.

## Bedingungen für unfreie SDKs und Codecs

| Komponente | Bedingungen |
| --- | --- |
| NVIDIA-GPU-Schnittstellen | GPU-beschleunigte Funktionen verwenden NVIDIAs [CUDA Toolkit und Grafiktreiber](https://docs.nvidia.com/cuda/eula/), das [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), das [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) sowie das [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk). Prüfe die Bedingungen von NVIDIA, bevor du diese Funktionen baust oder verwendest. |
| RED R3D und Blackmagic RAW | Der Codec-Worker und das IPC-Crate stehen unter der MIT-Lizenz. Jedes Hersteller-SDK und jede weiterverteilbare Laufzeitumgebung behält ihre eigenen Bedingungen: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) und [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Siehe [Unfreie Codecs](editor/integrations/nonfree-codecs.md) für die Einrichtung. |
| FDK AAC | Optionale FDK-AAC-Builds unterliegen gesonderten Hinweis-, Quellcodeverfügbarkeits- und Patentanforderungen gemäß der [FDK-AAC-Lizenz](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). Standardexporte von Shrimply linken stattdessen gegen die freie Shrimply-AAC-Bibliothek. |

## Lizenzen weiterer Komponenten

- **Compute-Server:** [Compute-Server-Lizenzen](compute-server/licenses.md)
  behandelt AGPLv3, MiniMax H3, IndexTTS, VGGT-1B und weitere heruntergeladene
  Modellgewichte.
- **Ebi:** [Mitgelieferte Grafiken und Schriftarten](ebi/development.md#bundled-artwork-and-fonts)
  behandelt Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX und
  KaTeX-Mathematikschriftarten.

Die vollständigen Bedingungen findest du in der
[Hauptlizenz](https://github.com/soirihiroka/shrimply/blob/main/LICENSE), der
[Compute-Server-Lizenz](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)
sowie den [Hinweisen zu Drittanbietersoftware](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
im Repository.
