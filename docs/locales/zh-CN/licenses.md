# 许可证

Shrimply 是自由软件，依据 GNU General Public License 第 3 版或更高版本获得许可。[计算服务器](servers/compute-server.md)则单独依据 GNU Affero General Public License 第 3 版或更高版本获得许可。

可选的 GPU 后端、编解码器以及下载的模型权重各有独立的许可条款，这些条款适用于相应的第三方组件，不会被 Shrimply 的 GPL 或 AGPL 许可证取代。

## 非自由 SDK 与编解码器条款

| 组件 | 条款 |
| --- | --- |
| NVIDIA GPU 接口 | GPU 加速功能使用 NVIDIA 的 [CUDA Toolkit 与显示驱动程序](https://docs.nvidia.com/cuda/eula/)、[OptiX SDK](https://developer.nvidia.com/designworks/optix/download)、[Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) 以及 [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk)。在构建或使用这些功能前，请查阅 NVIDIA 的相关条款。 |
| RED R3D 与 Blackmagic RAW | 编解码器工作进程和 IPC crate 采用 MIT 许可证。各厂商 SDK 及其可再分发运行时保留各自条款：[RED R3D SDK 许可协议](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) 和 [Blackmagic RAW SDK 协议](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2)。配置方法请参阅[非自由编解码器](editor/integrations/nonfree-codecs.md)。 |
| FDK AAC | 可选的 FDK AAC 构建受 [FDK AAC 许可证](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE) 约束，附带单独的声明、源码提供及专利要求。标准的 Shrimply 导出则会改为链接自由的 Shrimply AAC 库。 |

## 计算服务器与模型权重

计算服务器本身采用 GNU Affero General Public License 第 3 版或更高版本许可（[compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)）。下载的第三方模型权重保留其各自的许可协议：

<a id="minimax-h3-license"></a>

### MiniMax H3

MiniMax H3 视频生成权重受 **MiniMax H3 Community License Agreement** 约束。其使用限于适用区域（Applicable Territory，不包括欧盟、英国、韩国和美国），且在使用、分发及商业用途方面另有附加限制。下载该模型前，请阅读[上游 MiniMax H3 许可证](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)。

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 和 2.5 受 **bilibili Model Use License Agreement** 约束。下载这些模型前，请阅读以下协议：

- [上游 IndexTTS 许可证](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Shrimply 中随附的副本](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

VGGT_SPARK 和 VGGT-1B 模型权重采用 **Creative Commons Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)** 许可。

### 其他模型与声明

其他模型权重与依赖项——包括 SAM 2.1 (Apache 2.0)、PP-OCRv6 Small (Apache 2.0)、COLMAP (BSD 3-Clause)、VGGT-SLAM (BSD 2-Clause)、SALAD (GPLv3) 以及 Wan（[Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers)、[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)）——均列于 [compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md)。

## Ebi 随附的美术资源与字体

Ebi 在开源许可证下随附第三方图标库和数学字体；有关 Microsoft Fluent UI System Icons、Google Material Symbols、RaTeX 和 KaTeX 字体声明的链接请参阅 [Ebi 开发](ebi/development.md#bundled-artwork-and-fonts)，完整条款请参阅仓库中的[主许可证](https://github.com/soirihiroka/shrimply/blob/main/LICENSE)和[第三方声明](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)。
