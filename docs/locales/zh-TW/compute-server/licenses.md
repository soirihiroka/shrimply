# 運算伺服器授權條款

運算伺服器本身採用 GNU Affero General Public License 第 3 版或更新版本授權。請參閱 [compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)。

GPU 加速仰賴 NVIDIA 的 [CUDA Toolkit 與顯示驅動程式](https://docs.nvidia.com/cuda/eula/)。伺服器也會視需要下載第三方模型權重。這些權重保有各自的授權條款，且不受伺服器的 AGPL 授權涵蓋。

## 受限模型授權條款

<a id="minimax-h3-license"></a>

### MiniMax H3

MiniMax H3 影片生成權重受 **MiniMax H3 Community License Agreement** 規範。其使用僅限於適用地區（Applicable Territory），該地區排除歐盟、英國、南韓與美國，並對使用、散布與商業用途設有額外限制。下載模型前，請閱讀[上游 MiniMax H3 授權條款](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)。

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 與 2.5 受 **bilibili Model Use License Agreement** 規範。下載模型前，請先閱讀該協議：

- [上游 IndexTTS 授權條款](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Shrimply 內附複本](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

VGGT_SPARK 與 VGGT-1B 模型權重採用 **Creative Commons Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)** 授權。

## 其他隨附模型與聲明

其他模型權重與相依套件——包含 SAM 2.1 (Apache 2.0)、PP-OCRv6 Small (Apache 2.0)、COLMAP (BSD 3-Clause)、VGGT-SLAM (BSD 2-Clause)、SALAD (GPLv3) 與 Wan（[Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers)、[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)）——均列於 [compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md)。
