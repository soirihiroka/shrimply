# Codec không tự do

Các bản dựng Linux, macOS và Windows có thể mở trực tiếp các clip RED R3D (`.r3d`)
và Blackmagic RAW (`.braw`) cục bộ thông qua một tiến trình worker giải mã tách
biệt và bộ chuyển đổi (adapter) tương ứng của nhà cung cấp. Trình dựng vẫn giữ
nguyên đường dẫn FFmpeg tiêu chuẩn và biên dịch mà không cần các SDK độc quyền.

## RED R3D và Blackmagic RAW

| Định dạng | Khả dụng | Thiết lập |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak, ứng dụng macOS Apple Silicon, Windows x86-64 ZIP | Đi kèm sẵn tệp thực thi worker. Mở **Cài đặt → Tích hợp → Codec không tự do** để xem thỏa thuận người dùng cuối và tải bộ chuyển đổi cùng các thư viện chạy nền, sau đó bật hoặc tắt giải mã cho các clip mới. |
| Blackmagic RAW (`.braw`) và bản dựng tùy chỉnh | Biên dịch từ mã nguồn | Biên dịch worker và bộ chuyển đổi cùng các SDK của nhà cung cấp, sau đó trỏ `SHRIMPLY_BRAW_WORKER` hoặc `SHRIMPLY_RED_WORKER` tới tệp thực thi worker. Xem [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) để biết cờ biên dịch, phiên bản SDK và chi tiết đóng gói. |

## Truyền tải khung hình

Mỗi clip RAW đang mở chạy trong một tiến trình worker riêng. Các khung hình CPU
RGB48 sau khi giải mã được truyền qua bộ nhớ dùng chung bằng mẫu mượn iceoryx2
mà không cần sao chép thêm. Trên Linux với bộ chuyển đổi CUDA tùy chọn và trình
kết xuất NVIDIA tương thích, clip RED có thể giải nén và khử Bayer (debayer) trực
tiếp trên GPU qua CUDA IPC rồi chuyển sang Vulkan.

Để xem điều khoản giấy phép SDK và thư viện chạy nền của nhà cung cấp, xem
[Giấy phép](../../licenses.md#nonfree-sdk-and-codec-terms).
