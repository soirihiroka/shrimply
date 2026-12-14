# Blender

Trên máy tính, Shrimply sử dụng bản Blender đã cài đặt cục bộ để đọc và kết xuất
các tệp `.blend`. Trên macOS, tệp thực thi mặc định là
`/Applications/Blender.app/Contents/MacOS/Blender`. Để dùng bản cài đặt khác
hoặc cấu hình Blender trên các nền tảng khác, mở menu ứng dụng và chọn
Cài đặt → Tích hợp. Trong mục **Blender**, nhấp **Chọn…** và chọn tệp thực thi
Blender. Shrimply sẽ kiểm tra tệp thực thi đã chọn và ghi nhớ cho các dự án sau.

Blender đọc trực tiếp siêu dữ liệu tệp, bao gồm cả các tệp `.blend` nén. Bản cài
đặt Blender đã cấu hình phải hỗ trợ phiên bản của tệp. Quá trình nhập sẽ báo lỗi
nếu Blender không thể mở tệp.

Sau khi chọn Blender, nhập tệp `.blend` vào rãnh video bằng
Thêm → Nhập phương tiện…, hoặc kéo thả tệp vào dòng thời gian. Chọn mục đó để
thiết lập cảnh, lớp hiển thị (view layer), camera và tùy chọn xem trước trong
bảng thuộc tính.

Nguồn Blender cần được phê duyệt trước khi kiểm tra siêu dữ liệu hoặc kết xuất.
Xem [Tin cậy nguồn](../integrations.md#source-trust) để biết cách thiết lập tin
cậy tệp và thư mục.
