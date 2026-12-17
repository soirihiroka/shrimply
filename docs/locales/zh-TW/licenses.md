# 授權條款

Shrimply 是依 GNU General Public License 第 3 版或更新版本授權的自由軟體。[運算伺服器](servers/compute-server.md)則另行依 GNU Affero General Public License 第 3 版或更新版本授權。

選用的 GPU 後端、編解碼器與下載的模型權重皆保有各自的授權條款，這些條款適用於對應的第三方元件，且不會被 Shrimply 的 GPL 或 AGPL 授權條款取代。

## 非自由 SDK 與編解碼器條款

| 元件 | 條款 |
| --- | --- |
| NVIDIA GPU 介面 | GPU 加速功能使用 NVIDIA 的 [CUDA Toolkit 與顯示驅動程式](https://docs.nvidia.com/cuda/eula/)、[OptiX SDK](https://developer.nvidia.com/designworks/optix/download)、[Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) 及 [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk)。建置或使用這些功能前，請先檢閱 NVIDIA 的條款。 |
| RED R3D 與 Blackmagic RAW | 編解碼器工作程序與 IPC crate 採用 MIT 授權。各廠商 SDK 與可轉散發的執行時期環境各自保有其條款：[RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) 與 [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2)。設定方式請參閱[非自由編解碼器](editor/integrations/nonfree-codecs.md)。 |
| FDK AAC | 選用的 FDK AAC 建置版本依據 [FDK AAC 授權條款](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE)附帶獨立的聲明、原始碼提供與專利要求。標準 Shrimply 匯出則改為連結自由的 Shrimply AAC 函式庫。 |

## 運算伺服器與模型權重

運算伺服器本身採用 GNU Affero General Public License 第 3 版或更新版本授權（[compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)）。下載的第三方模型權重保有各自的授權協議：

<a id="minimax-h3-license"></a>

### MiniMax H3

MiniMax H3 影片生成權重受 **MiniMax H3 Community License Agreement** 規範。其使用僅限於適用地區（Applicable Territory，該地區排除歐盟、英國、南韓與美國），並對使用、散布與商業用途設有額外限制。下載模型前，請閱讀[上游 MiniMax H3 授權條款](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)。

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 與 2.5 受 **bilibili Model Use License Agreement** 規範。下載模型前，請先閱讀該協議：

- [上游 IndexTTS 授權條款](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Shrimply 內附複本](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

VGGT_SPARK 與 VGGT-1B 模型權重採用 **Creative Commons Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)** 授權。

### 其他模型與聲明

其他模型權重與相依套件——包含 SAM 2.1 (Apache 2.0)、PP-OCRv6 Small (Apache 2.0)、COLMAP (BSD 3-Clause)、VGGT-SLAM (BSD 2-Clause)、SALAD (GPLv3) 與 Wan（[Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers)、[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)）——均列於 [compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md)。

## Ebi 隨附的圖示與字型

Ebi 依據開放原始碼授權條款隨附第三方圖示目錄與數學字型；Microsoft Fluent UI System Icons、Google Material Symbols、RaTeX 與 KaTeX 字型聲明的連結請參閱 [Ebi 開發](ebi/development.md#bundled-artwork-and-fonts)，完整條款請參閱儲存庫中的[主要授權條款](https://github.com/soirihiroka/shrimply/blob/main/LICENSE)與[第三方聲明](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)。
