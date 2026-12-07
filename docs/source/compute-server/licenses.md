# Compute Server Licenses

The compute server itself is licensed under the GNU Affero General Public
License, version 3 or later. See
[compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE).

GPU acceleration relies on NVIDIA's
[CUDA Toolkit and display driver](https://docs.nvidia.com/cuda/eula/). The
server also downloads third-party model weights on demand. Those weights keep
their own license terms and are not covered by the server's AGPL license.

## Restricted model licenses

<a id="minimax-h3-license"></a>

### MiniMax H3

MiniMax H3 video generation weights are governed by the **MiniMax H3 Community
License Agreement**. Use is restricted to its Applicable Territory, which
excludes the European Union, the United Kingdom, South Korea, and the United
States, with additional restrictions on use, distribution, and commercial use.
Read the [upstream MiniMax H3 license](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)
before downloading the model.

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 and 2.5 are governed by the **bilibili Model Use License Agreement**.
Read the agreement before downloading the models:

- [Upstream IndexTTS license](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Included copy in Shrimply](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

VGGT_SPARK and VGGT-1B model weights are licensed under **Creative Commons
Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**.

## Other bundled models and notices

Additional model weights and dependencies—including SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3), and Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers))—are
tracked in
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).
