# Blender

Trên máy tính, Shrimply sử dụng bản cài đặt Blender cục bộ để kiểm tra và kết
xuất các tệp `.blend` trực tiếp trên dòng thời gian. Nguồn Blender cần được phê
duyệt trước khi kiểm tra hoặc kết xuất; xem
[Tin cậy nguồn](../integrations.md#source-trust).

Các cảnh Blender chỉ hoạt động trong dự án cục bộ trên máy tính và không tương thích với dự án chia sẻ trên [Project Server](../../servers/project-server.md) hoặc [trình chỉnh sửa web](../web.md). Vì Blender chạy cục bộ và các tệp `.blend` có thể phụ thuộc vào kết cấu bên ngoài, thư viện liên kết và các tệp khác nằm ngoài máy chủ dự án, hãy kết xuất cảnh Blender thành tệp phương tiện trước khi thêm vào dự án chia sẻ.

## Thiết lập

Trên macOS, Shrimply mặc định kiểm tra
`/Applications/Blender.app/Contents/MacOS/Blender`. Để chọn bản cài đặt khác
(hoặc thiết lập Blender trên Linux và Windows), mở **Cài đặt → Tích hợp**, nhấp
**Chọn…** dưới mục Blender rồi chọn tệp thực thi Blender. Phiên bản Blender được
chọn phải hỗ trợ tệp `.blend` của bạn (bao gồm cả các tệp `.blend` nén).

## Sử dụng cảnh trên dòng thời gian

Kéo tệp `.blend` vào một rãnh video hoặc chọn **Thêm → Nhập phương tiện…**. Chọn
clip để chọn cảnh, lớp hiển thị (view layer), camera và cài đặt xem trước trong
bảng thuộc tính.
