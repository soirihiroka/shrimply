# Licenses

Shrimply is free software licensed under the GNU General Public License,
version 3 or later. The [compute server](servers/compute-server.md) is licensed
separately under the GNU Affero General Public License, version 3 or later.

Optional GPU backends, codecs, and downloaded model weights carry their own
license terms, which apply to those third-party components and are not replaced
by Shrimply's GPL or AGPL license.

## Nonfree SDK and codec terms

| Component | Terms |
| --- | --- |
| NVIDIA GPU interfaces | GPU-accelerated features use NVIDIA's [CUDA Toolkit and display driver](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk), and [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk). Review NVIDIA's terms before building or using those features. |
| RED R3D and Blackmagic RAW | The codec worker and IPC crate are MIT licensed. Each vendor SDK and redistributable runtime keeps its own terms: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) and [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). See [Nonfree Codecs](editor/integrations/nonfree-codecs.md) for setup. |
| FDK AAC | Optional FDK AAC builds carry separate notice, source-availability, and patent requirements under the [FDK AAC license](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). Standard Shrimply exports link the free Shrimply AAC library instead. |

## Compute server and model weights

The compute server itself is licensed under the GNU Affero General Public
License, version 3 or later
([compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)).
Downloaded third-party model weights keep their own license agreements:

<a id="minimax-h3-license"></a>

### MiniMax H3

MiniMax H3 video generation weights are governed by the **MiniMax H3 Community
License Agreement**. Use is restricted to its Applicable Territory (which
excludes the European Union, the United Kingdom, South Korea, and the United
States), with additional restrictions on use, distribution, and commercial use.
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

### Other models and notices

Additional model weights and dependencies, including SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3), and Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)), are
listed in
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).

## Bundled Ebi artwork and fonts

Ebi bundles third-party icon catalogs and math fonts under open-source licenses;
see [Ebi Development](ebi/development.md#bundled-artwork-and-fonts) for links to
the Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX, and KaTeX
font notices, and see the repository's
[main license](https://github.com/soirihiroka/shrimply/blob/main/LICENSE) and
[third-party notices](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
for complete terms.
