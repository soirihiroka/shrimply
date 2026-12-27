# Máy chủ

Shrimply chỉnh sửa và xuất tệp cục bộ mà không cần máy chủ. Hai máy chủ tự lưu
trữ tùy chọn — cả hai đều được cấu hình trong **Cài đặt → Máy chủ** — bổ sung
khả năng chỉnh sửa cộng tác và suy luận GPU từ xa.

| Máy chủ | Mục cài đặt | Mục đích | Cổng mặc định | Đăng nhập |
| --- | --- | --- | --- | --- |
| [Máy chủ dự án](project-server.md) | Máy chủ dự án | Dự án chia sẻ, lịch sử phiên bản, phương tiện đồng bộ và chuyển tiếp ghi hình trực tiếp | `27486` | Tên người dùng và mật khẩu |
| [Máy chủ tính toán](compute-server.md) | Máy chủ suy luận | Chuyển giọng nói thành văn bản, chuyển văn bản thành giọng nói, chuyển đổi giọng nói, OCR trong bản xem trước, phân đoạn SAM 2, theo dõi camera 3D và tạo video | `27487` | Không (mạng tin cậy hoặc proxy) |

## Nên chạy máy chủ nào

- Chỉnh sửa cục bộ cá nhân không cần đến bất kỳ máy chủ nào.
- Chạy [Máy chủ dự án](project-server.md) để cộng tác trên dòng thời gian
  chung, đồng bộ phương tiện giữa các máy hoặc quản lý phiên bản dự án từ
  [CLI](../editor/cli.md).
- Chạy [Máy chủ tính toán](compute-server.md) trên máy Linux x86-64 (có GPU
  NVIDIA cho các mô hình CUDA, hoặc chỉ CPU cho các mô hình được hỗ trợ) và thêm
  vào **Cài đặt → Máy chủ → Máy chủ suy luận**. Để tạo video và âm thanh trên
  đám mây mà không cần tự lưu trữ máy chủ, hãy dùng
  [khóa API Google AI](../editor/integrations/google-ai.md).

Để biên dịch hoặc chạy một trong hai máy chủ từ mã nguồn, hãy xem
[Phát triển máy chủ](development.md).
