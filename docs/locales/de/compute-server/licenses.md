# Compute-Server-Lizenzen

Der Compute-Server selbst ist unter der GNU Affero General Public License, Version 3 oder neuer, lizenziert. Siehe [compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE).

Die GPU-Beschleunigung stützt sich auf das [CUDA Toolkit und den Anzeigetreiber](https://docs.nvidia.com/cuda/eula/) von NVIDIA. Zudem lädt der Server bei Bedarf Modellgewichte von Drittanbietern herunter. Diese Gewichte unterliegen ihren eigenen Lizenzbedingungen und fallen nicht unter die AGPL-Lizenz des Servers.

## Eingeschränkte Modelllizenzen

<a id="minimax-h3-license"></a>

### MiniMax H3

Die Gewichte für die Videogenerierung von MiniMax H3 unterliegen dem **MiniMax H3 Community License Agreement**. Die Nutzung ist auf das darin festgelegte Geltungsgebiet (Applicable Territory) beschränkt, das die Europäische Union, das Vereinigte Königreich, Südkorea und die Vereinigten Staaten ausschließt, und unterliegt weiteren Beschränkungen hinsichtlich Nutzung, Weitergabe und kommerzieller Verwendung. Lies die [Upstream-Lizenz von MiniMax H3](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE), bevor du das Modell herunterlädst.

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 und 2.5 unterliegen dem **bilibili Model Use License Agreement**. Lies die Vereinbarung, bevor du die Modelle herunterlädst:

- [Upstream-Lizenz von IndexTTS](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [In Shrimply enthaltene Kopie](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

Die Modellgewichte von VGGT_SPARK und VGGT-1B sind unter **Creative Commons Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)** lizenziert.

## Weitere enthaltene Modelle und Hinweise

Weitere Modellgewichte und Abhängigkeiten – darunter SAM 2.1 (Apache 2.0), PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause), SALAD (GPLv3) und Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers), [Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) – sind in [compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md) aufgeführt.
