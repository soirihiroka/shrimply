# Web (Thử nghiệm)

Trình chỉnh sửa web đang ở giai đoạn thử nghiệm và không được khuyến nghị cho công việc thực tế. Hãy dùng bản dựng gốc cho các dự án thực sự.

## Yêu cầu

- Trình duyệt máy tính để bàn có bật WebGPU, WebCodecs và tăng tốc phần cứng (như Chrome hoặc Edge).

## Mở trong trình duyệt

Mở [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) (Tumbleweed) hoặc [dev.shrimply.pages.dev/editor](https://dev.shrimply.pages.dev/editor/) (Dev) để dùng thử Shrimply trên trình duyệt mà không cần cài đặt gì.

Để ưu tiên GPU rời hoặc GPU tích hợp trên hệ thống nhiều GPU, mở **Cài đặt → Hiệu năng**, đổi tùy chọn mức tiêu thụ điện WebGPU (Hiệu năng cao, Mặc định của trình duyệt hoặc Tiết kiệm điện), rồi tải lại thẻ.

## Lưu dự án

- **Trình duyệt này** (mặc định) lưu giữ dự án ngay trong hồ sơ trình duyệt hiện tại của bạn để mở lại trong những lần truy cập sau. Xóa dữ liệu trang web sẽ xóa các dự án lưu trong trình duyệt.
- **Tệp cục bộ** đọc và ghi tệp `.shrimp` trên đĩa đối với các trình duyệt hỗ trợ truy cập tệp gốc.
- **Máy chủ dự án** mở các dự án chia sẻ khi kết nối tới một [Máy chủ dự án](../servers/project-server.md) trong **Cài đặt → Máy chủ → Máy chủ dự án**.

Chọn **Lưu thành** để tải bản sao lưu `.shrimp` xuống đĩa, và giữ lại các tệp phương tiện nguồn để bạn có thể liên kết lại nếu đổi trình duyệt hoặc máy tính.

## Tính năng chỉ có trên máy tính để bàn

- Các công cụ tiến trình bên ngoài ([Blender](integrations/blender.md), [Manim](integrations/manim.md), [Codec không tự do](integrations/nonfree-codecs.md), [GitHub Copilot](integrations/copilot.md), [CLI](cli.md) và **Xóa khoảng lặng**) yêu cầu bản cài đặt trên máy tính để bàn.
- Bộ mã hóa video WebCodecs của trình duyệt không xuất rãnh video trong suốt (hãy dùng GIF hoặc APNG để giữ độ trong suốt, hoặc xuất trên bản máy tính để bàn).
