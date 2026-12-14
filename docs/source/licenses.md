# Licenses

Shrimply is free software licensed under the GNU General Public License,
version 3 or later. The compute server is licensed separately under the GNU
Affero General Public License, version 3 or later.

Some optional features and GPU backends depend on vendor SDKs, runtimes, or
model weights with separate license terms. Those terms apply to the third-party
components and are not replaced by Shrimply's GPL or AGPL license.

## Nonfree SDK and codec terms

| Component | Terms |
| --- | --- |
| NVIDIA GPU interfaces | GPU-accelerated features use NVIDIA's [CUDA Toolkit and display driver](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk), and [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk). Review NVIDIA's terms before building or using those features. |
| RED R3D and Blackmagic RAW | The codec worker and IPC crate are MIT licensed. Each vendor SDK and redistributable runtime keeps its own terms: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) and [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). See [Nonfree Codecs](editor/integrations/nonfree-codecs.md) for setup. |
| FDK AAC | Optional FDK AAC builds carry separate notice, source-availability, and patent requirements under the [FDK AAC license](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). Standard Shrimply exports link the free Shrimply AAC library instead. |

## Other component licenses

- **Compute Server:** [Compute Server Licenses](compute-server/licenses.md)
  covers AGPLv3, MiniMax H3, IndexTTS, VGGT-1B, and other downloaded model
  weights.
- **Ebi:** [Bundled artwork and fonts](ebi/development.md#bundled-artwork-and-fonts)
  covers Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX, and
  KaTeX math fonts.

See the repository's
[main license](https://github.com/soirihiroka/shrimply/blob/main/LICENSE),
[compute server license](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE),
and [third-party notices](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
for the complete terms.
