# GitHub Copilot

Shrimply có thể hiển thị gợi ý nội tuyến từ GitHub Copilot khi chỉnh sửa
[biểu thức thuộc tính](../../ebi/expressions.md) và tệp `.ebi` trong tab **Mã nguồn**
của bảng thuộc tính clip. Chọn **Xem trước** để xem hoạt ảnh và **Mã nguồn** để quay lại mã.

## Thiết lập

1. Mở **Cài đặt → Tích hợp → GitHub Copilot**.
2. Nếu bạn thấy nút **Cài đặt**, hãy chọn nó để tải về
   [máy chủ ngôn ngữ GitHub Copilot](https://github.com/github/copilot-language-server-release#readme)
   độc lập từ npm. Shrimply sẽ xác minh bản tải xuống và cài đặt cho tài khoản
   người dùng của bạn. Bạn có thể bỏ qua bước này nếu Shrimply đã tìm thấy
   `copilot-language-server` trên `PATH`.
3. Chọn **Đăng nhập** và nhập mã thiết bị hiển thị trong Shrimply vào trang
   GitHub vừa mở.

Trình cài đặt hỗ trợ Linux, macOS và Windows trên kiến trúc x64 và ARM64.
Nó hoạt động mà không cần cài sẵn Node.js, npm hay Bun.

Shrimply tự động khôi phục phiên đăng nhập đã lưu ở các lần khởi chạy sau.

## Gợi ý nội tuyến

Dùng công tắc **Gợi ý nội tuyến** trong mục **GitHub Copilot** để bật hoặc tắt
gợi ý mà vẫn giữ trạng thái đăng nhập. Khi bật, Shrimply sẽ chia sẻ biểu thức
đang chỉnh sửa cùng phần tài liệu tham khảo Ebi liên quan, hoặc mã nguồn tệp Ebi
đang mở, với GitHub Copilot.

Gợi ý xuất hiện ở cuối dòng:

- <kbd>Tab</kbd>: chấp nhận gợi ý
- <kbd>Esc</kbd>: đóng gợi ý
- <kbd>Ctrl+Shift+Space</kbd>: yêu cầu gợi ý thủ công
