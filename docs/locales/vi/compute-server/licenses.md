# Giấy phép Máy chủ tính toán

Bản thân máy chủ tính toán được cấp phép theo Giấy phép Công cộng GNU Affero
(GNU Affero General Public License), phiên bản 3 trở lên. Xem
[compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE).

Tính năng tăng tốc GPU phụ thuộc vào
[CUDA Toolkit và trình điều khiển hiển thị](https://docs.nvidia.com/cuda/eula/) của NVIDIA.
Máy chủ cũng tải xuống các trọng số mô hình của bên thứ ba theo yêu cầu. Các trọng số này giữ nguyên
điều khoản giấy phép riêng và không thuộc phạm vi giấy phép AGPL của máy chủ.

## Giấy phép mô hình có hạn chế

<a id="minimax-h3-license"></a>

### MiniMax H3

Trọng số tạo video MiniMax H3 chịu sự điều chỉnh của **Thỏa thuận Giấy phép Cộng đồng MiniMax H3**
(**MiniMax H3 Community License Agreement**). Việc sử dụng bị giới hạn trong Lãnh thổ Áp dụng (Applicable Territory),
không bao gồm Liên minh Châu Âu, Vương quốc Anh, Hàn Quốc và Hoa Kỳ,
cùng các hạn chế bổ sung về việc sử dụng, phân phối và sử dụng thương mại.
Hãy đọc [giấy phép MiniMax H3 gốc](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)
trước khi tải xuống mô hình.

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 và 2.5 chịu sự điều chỉnh của **Thỏa thuận Giấy phép Sử dụng Mô hình bilibili**
(**bilibili Model Use License Agreement**).
Hãy đọc thỏa thuận trước khi tải xuống các mô hình:

- [Giấy phép IndexTTS gốc](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Bản sao đi kèm trong Shrimply](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

Trọng số mô hình VGGT_SPARK và VGGT-1B được cấp phép theo **Creative Commons
Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**.

## Các mô hình và thông báo đi kèm khác

Các trọng số mô hình và thư viện phụ thuộc bổ sung—bao gồm SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3) và Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers))—được
liệt kê trong
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).
