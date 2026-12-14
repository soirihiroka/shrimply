# 授權條款

Shrimply 是依 GNU General Public License 第 3 版或更新版本授權的自由軟體。運算伺服器則另行依 GNU Affero General Public License 第 3 版或更新版本授權。

部分選用功能與 GPU 後端會依賴具有獨立授權條款的廠商 SDK、執行時期環境或模型權重。這些條款適用於對應的第三方元件，且不會被 Shrimply 的 GPL 或 AGPL 授權條款取代。

## 非自由 SDK 與編解碼器條款

| 元件 | 條款 |
| --- | --- |
| NVIDIA GPU 介面 | GPU 加速功能使用 NVIDIA 的 [CUDA Toolkit 與顯示驅動程式](https://docs.nvidia.com/cuda/eula/)、[OptiX SDK](https://developer.nvidia.com/designworks/optix/download)、[Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) 及 [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk)。建置或使用這些功能前，請先檢閱 NVIDIA 的條款。 |
| RED R3D 與 Blackmagic RAW | 編解碼器工作程序與 IPC crate 採用 MIT 授權。各廠商 SDK 與可轉散發的執行時期環境各自保有其條款：[RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) 與 [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2)。設定方式請參閱[非自由編解碼器](editor/integrations/nonfree-codecs.md)。 |
| FDK AAC | 選用的 FDK AAC 建置版本依據 [FDK AAC 授權條款](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE)附帶獨立的聲明、原始碼提供與專利要求。標準 Shrimply 匯出則改為連結自由的 Shrimply AAC 函式庫。 |

## 其他元件授權條款

- **運算伺服器：** [運算伺服器授權條款](compute-server/licenses.md)涵蓋 AGPLv3、MiniMax H3、IndexTTS、VGGT-1B 及其他下載的模型權重。
- **Ebi：** [隨附圖示與字型](ebi/development.md#bundled-artwork-and-fonts)涵蓋 Microsoft Fluent UI System Icons、Google Material Symbols、RaTeX 與 KaTeX 數學字型。

完整條款請參閱儲存庫中的[主要授權條款](https://github.com/soirihiroka/shrimply/blob/main/LICENSE)、[運算伺服器授權條款](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)以及[第三方聲明](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)。
