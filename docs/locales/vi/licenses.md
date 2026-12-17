# Giấy phép

Shrimply là phần mềm tự do được cấp phép theo Giấy phép Công cộng GNU (GNU
General Public License), phiên bản 3 trở lên. [Máy chủ tính toán](servers/compute-server.md)
được cấp phép riêng theo Giấy phép Công cộng GNU Affero (GNU Affero General
Public License), phiên bản 3 trở lên.

Các backend GPU tùy chọn, codec và trọng số mô hình tải xuống có điều khoản giấy
phép riêng, áp dụng cho các thành phần bên thứ ba đó và không bị thay thế bởi
giấy phép GPL hay AGPL của Shrimply.

## Điều khoản SDK và codec không tự do

| Thành phần | Điều khoản |
| --- | --- |
| Giao diện GPU NVIDIA | Các tính năng tăng tốc bằng GPU sử dụng [CUDA Toolkit và trình điều khiển hiển thị](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) và [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) của NVIDIA. Hãy xem xét các điều khoản của NVIDIA trước khi dựng hoặc sử dụng các tính năng này. |
| RED R3D và Blackmagic RAW | Worker codec và crate IPC được cấp phép theo giấy phép MIT. Mỗi SDK của nhà cung cấp và môi trường thực thi có thể phân phối lại đều giữ nguyên điều khoản riêng: [Thỏa thuận Giấy phép RED R3D SDK](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) và [Thỏa thuận Blackmagic RAW SDK](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Xem [Codec không tự do](editor/integrations/nonfree-codecs.md) để thiết lập. |
| FDK AAC | Các bản dựng FDK AAC tùy chọn có các yêu cầu riêng về thông báo, cung cấp mã nguồn và bằng sáng chế theo [giấy phép FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). Các bản xuất Shrimply tiêu chuẩn sẽ liên kết với thư viện Shrimply AAC tự do thay thế. |

## Máy chủ tính toán và trọng số mô hình

Bản thân máy chủ tính toán được cấp phép theo Giấy phép Công cộng GNU Affero
(GNU Affero General Public License), phiên bản 3 trở lên
([compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)).
Các trọng số mô hình của bên thứ ba được tải xuống vẫn giữ nguyên thỏa thuận
giấy phép riêng của chúng:

<a id="minimax-h3-license"></a>

### MiniMax H3

Trọng số tạo video MiniMax H3 chịu sự điều chỉnh của **Thỏa thuận Giấy phép Cộng
đồng MiniMax H3** (**MiniMax H3 Community License Agreement**). Việc sử dụng bị
giới hạn trong Lãnh thổ Áp dụng (không bao gồm Liên minh Châu Âu, Vương quốc
Anh, Hàn Quốc và Hoa Kỳ), cùng các hạn chế bổ sung về việc sử dụng, phân phối và
sử dụng thương mại. Hãy đọc [giấy phép MiniMax H3 gốc](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)
trước khi tải xuống mô hình.

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 và 2.5 chịu sự điều chỉnh của **Thỏa thuận Giấy phép Sử dụng Mô hình
bilibili** (**bilibili Model Use License Agreement**). Hãy đọc thỏa thuận trước
khi tải xuống các mô hình:

- [Giấy phép IndexTTS gốc](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Bản sao đi kèm trong Shrimply](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

Trọng số mô hình VGGT_SPARK và VGGT-1B được cấp phép theo **Creative Commons
Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**.

### Các mô hình và thông báo khác

Các trọng số mô hình và thư viện phụ thuộc bổ sung—bao gồm SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3) và Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers))—được liệt
kê trong
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).

## Tài nguyên đồ họa và phông chữ đi kèm trong Ebi

Ebi tích hợp sẵn các bộ biểu tượng và phông chữ toán học của bên thứ ba theo
giấy phép mã nguồn mở; xem
[Phát triển Ebi](ebi/development.md#bundled-artwork-and-fonts) để có liên kết
tới các thông báo của Microsoft Fluent UI System Icons, Google Material Symbols,
RaTeX và phông chữ KaTeX, đồng thời xem
[giấy phép chính](https://github.com/soirihiroka/shrimply/blob/main/LICENSE) và
[thông báo bên thứ ba](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
trong kho mã nguồn để biết đầy đủ điều khoản.
