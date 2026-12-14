# 许可证

Shrimply 是自由软件，依据 GNU General Public License 第 3 版或更高版本获得许可。计算服务器则单独依据 GNU Affero General Public License 第 3 版或更高版本获得许可。

部分可选功能和 GPU 后端依赖于具有独立许可条款的厂商 SDK、运行时或模型权重。这些条款适用于相应第三方组件，不会被 Shrimply 的 GPL 或 AGPL 许可证取代。

## 非自由 SDK 与编解码器条款

| 组件 | 条款 |
| --- | --- |
| NVIDIA GPU 接口 | GPU 加速功能使用 NVIDIA 的 [CUDA Toolkit 与显示驱动程序](https://docs.nvidia.com/cuda/eula/)、[OptiX SDK](https://developer.nvidia.com/designworks/optix/download)、[Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) 以及 [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk)。在构建或使用这些功能前，请查阅 NVIDIA 的相关条款。 |
| RED R3D 与 Blackmagic RAW | 编解码器工作进程和 IPC crate 采用 MIT 许可证。各厂商 SDK 及其可再分发运行时保留各自条款：[RED R3D SDK 许可协议](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) 和 [Blackmagic RAW SDK 协议](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2)。配置方法请参阅[非自由编解码器](editor/integrations/nonfree-codecs.md)。 |
| FDK AAC | 可选的 FDK AAC 构建受 [FDK AAC 许可证](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE) 约束，附带单独的声明、源码提供及专利要求。标准的 Shrimply 导出则会改为链接自由的 Shrimply AAC 库。 |

## 其他组件许可证

- **计算服务器：** [计算服务器许可证](compute-server/licenses.md) 涵盖 AGPLv3、MiniMax H3、IndexTTS、VGGT-1B 及其他已下载的模型权重。
- **Ebi：** [随附美术资源与字体](ebi/development.md#bundled-artwork-and-fonts) 涵盖 Microsoft Fluent UI System Icons、Google Material Symbols、RaTeX 和 KaTeX 数学字体。

请参阅仓库中的[主许可证](https://github.com/soirihiroka/shrimply/blob/main/LICENSE)、[计算服务器许可证](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)和[第三方声明](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)以了解完整条款。
