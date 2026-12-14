# Giấy phép

Shrimply là phần mềm tự do được cấp phép theo Giấy phép Công cộng GNU (GNU General Public License),
phiên bản 3 trở lên. Máy chủ tính toán được cấp phép riêng theo Giấy phép Công cộng GNU Affero
(GNU Affero General Public License), phiên bản 3 trở lên.

Một số tính năng tùy chọn và backend GPU phụ thuộc vào SDK của nhà cung cấp, môi trường thực thi hoặc
trọng số mô hình có điều khoản giấy phép riêng. Các điều khoản đó áp dụng cho những thành phần
bên thứ ba và không bị thay thế bởi giấy phép GPL hay AGPL của Shrimply.

## Điều khoản SDK và codec không tự do

| Thành phần | Điều khoản |
| --- | --- |
| Giao diện GPU NVIDIA | Các tính năng tăng tốc bằng GPU sử dụng [CUDA Toolkit và trình điều khiển hiển thị](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) và [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) của NVIDIA. Hãy xem xét các điều khoản của NVIDIA trước khi dựng hoặc sử dụng các tính năng này. |
| RED R3D và Blackmagic RAW | Worker codec và crate IPC được cấp phép theo giấy phép MIT. Mỗi SDK của nhà cung cấp và môi trường thực thi có thể phân phối lại đều giữ nguyên điều khoản riêng: [Thỏa thuận Giấy phép RED R3D SDK](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) và [Thỏa thuận Blackmagic RAW SDK](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Xem [Codec không tự do](editor/integrations/nonfree-codecs.md) để thiết lập. |
| FDK AAC | Các bản dựng FDK AAC tùy chọn có các yêu cầu riêng về thông báo, cung cấp mã nguồn và bằng sáng chế theo [giấy phép FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). Các bản xuất Shrimply tiêu chuẩn sẽ liên kết với thư viện Shrimply AAC tự do thay thế. |

## Giấy phép của các thành phần khác

- **Máy chủ tính toán:** [Giấy phép Máy chủ tính toán](compute-server/licenses.md)
  bao gồm AGPLv3, MiniMax H3, IndexTTS, VGGT-1B và các trọng số mô hình được tải xuống khác.
- **Ebi:** [Tài nguyên đồ họa và phông chữ đi kèm](ebi/development.md#bundled-artwork-and-fonts)
  bao gồm Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX và
  các phông chữ toán học KaTeX.

Xem [giấy phép chính](https://github.com/soirihiroka/shrimply/blob/main/LICENSE),
[giấy phép máy chủ tính toán](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)
và [thông báo bên thứ ba](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
trong kho mã nguồn để biết đầy đủ các điều khoản.
