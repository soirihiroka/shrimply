# 计算服务器许可证

计算服务器本身采用 GNU Affero General Public License（第 3 版或更高版本）许可。请参阅 [compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)。

GPU 加速依赖于 NVIDIA 的 [CUDA Toolkit 和显示驱动程序](https://docs.nvidia.com/cuda/eula/)。服务器还会按需下载第三方模型权重。这些权重保留其各自的许可条款，不受服务器 AGPL 许可证的约束。

## 受限模型许可证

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

## 其他随附模型与声明

其他模型权重与依赖项——包括 SAM 2.1 (Apache 2.0)、PP-OCRv6 Small (Apache 2.0)、COLMAP (BSD 3-Clause)、VGGT-SLAM (BSD 2-Clause)、SALAD (GPLv3) 以及 Wan（[Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers)、[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)）——均记录在 [compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md) 中。
