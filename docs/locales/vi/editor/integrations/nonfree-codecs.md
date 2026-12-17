# Codec không tự do

Các bản dựng máy tính trên Linux, macOS và Windows có thể giải mã cảnh quay RED
R3D (`.r3d`) và Blackmagic RAW (`.braw`) cục bộ thông qua một tiến trình worker
tách biệt mà không cần đóng gói các SDK độc quyền của nhà cung cấp vào tệp thực
thi chính của trình dựng.

## Thiết lập theo định dạng

| Định dạng | Khả dụng | Thiết lập |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak, ứng dụng macOS Apple Silicon, bản dựng Windows x86-64 | Mở **Cài đặt → Tích hợp → Codec không tự do**, xem thỏa thuận giấy phép của nhà cung cấp, tải xuống bộ chuyển đổi và các thư viện chạy nền, sau đó bật giải mã cho các clip mới. |
| Blackmagic RAW (`.braw`) và bản dựng tùy chỉnh | Biên dịch từ mã nguồn | Biên dịch worker và bộ chuyển đổi của nhà cung cấp với các SDK tương ứng, sau đó trỏ `SHRIMPLY_BRAW_WORKER` hoặc `SHRIMPLY_RED_WORKER` tới tệp thực thi worker. Xem [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) để biết phiên bản SDK và cờ biên dịch. |

Để xem điều khoản giấy phép SDK và thư viện chạy nền của nhà cung cấp, xem
[Giấy phép](../../licenses.md#nonfree-sdk-and-codec-terms).
