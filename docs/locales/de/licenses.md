# Lizenzen

Shrimply ist freie Software, lizenziert unter der GNU General Public License,
Version 3 oder neuer. Der [Compute-Server](servers/compute-server.md) ist separat
unter der GNU Affero General Public License, Version 3 oder neuer, lizenziert.

Optionale GPU-Backends, Codecs und heruntergeladene Modellgewichte unterliegen
ihren eigenen Lizenzbedingungen. Diese gelten für die jeweiligen
Drittanbieterkomponenten und werden nicht durch die GPL- oder AGPL-Lizenz von
Shrimply ersetzt.

## Bedingungen für unfreie SDKs und Codecs

| Komponente | Bedingungen |
| --- | --- |
| NVIDIA-GPU-Schnittstellen | GPU-beschleunigte Funktionen verwenden NVIDIAs [CUDA Toolkit und Grafiktreiber](https://docs.nvidia.com/cuda/eula/), das [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), das [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) sowie das [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk). Prüfe die Bedingungen von NVIDIA, bevor du diese Funktionen baust oder verwendest. |
| RED R3D und Blackmagic RAW | Der Codec-Worker und das IPC-Crate stehen unter der MIT-Lizenz. Jedes Hersteller-SDK und jede weiterverteilbare Laufzeitumgebung behält ihre eigenen Bedingungen: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) und [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Siehe [Unfreie Codecs](editor/integrations/nonfree-codecs.md) für die Einrichtung. |
| FDK AAC | Optionale FDK-AAC-Builds unterliegen gesonderten Hinweis-, Quellcodeverfügbarkeits- und Patentanforderungen gemäß der [FDK-AAC-Lizenz](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). Standardexporte von Shrimply linken stattdessen gegen die freie Shrimply-AAC-Bibliothek. |

## Compute-Server und Modellgewichte

Der Compute-Server selbst ist unter der GNU Affero General Public License,
Version 3 oder neuer, lizenziert
([compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)).
Heruntergeladene Modellgewichte von Drittanbietern behalten ihre eigenen
Lizenzvereinbarungen:

<a id="minimax-h3-license"></a>

### MiniMax H3

Die Gewichte für die Videogenerierung von MiniMax H3 unterliegen dem **MiniMax H3
Community License Agreement**. Die Nutzung ist auf das darin festgelegte
Geltungsgebiet (Applicable Territory) beschränkt, das die Europäische Union, das
Vereinigte Königreich, Südkorea und die Vereinigten Staaten ausschließt, und
unterliegt weiteren Beschränkungen hinsichtlich Nutzung, Weitergabe und
kommerzieller Verwendung. Lies die [Upstream-Lizenz von MiniMax H3](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE),
bevor du das Modell herunterlädst.

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 und 2.5 unterliegen dem **bilibili Model Use License Agreement**.
Lies die Vereinbarung, bevor du die Modelle herunterlädst:

- [Upstream-Lizenz von IndexTTS](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [In Shrimply enthaltene Kopie](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

Die Modellgewichte von VGGT_SPARK und VGGT-1B sind unter **Creative Commons
Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)** lizenziert.

### Weitere Modelle und Hinweise

Weitere Modellgewichte und Abhängigkeiten – darunter SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3) und Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) – sind in
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md)
aufgeführt.

## Mitgelieferte Ebi-Grafiken und -Schriftarten

Ebi bündelt Symbolkataloge und Mathematikschriftarten von Drittanbietern unter
Open-Source-Lizenzen; siehe
[Ebi-Entwicklung](ebi/development.md#bundled-artwork-and-fonts) für Links zu den
Hinweisen für Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX
und KaTeX-Schriftarten sowie die
[Hauptlizenz](https://github.com/soirihiroka/shrimply/blob/main/LICENSE) und die
[Hinweise zu Drittanbietersoftware](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
im Repository für die vollständigen Bedingungen.
