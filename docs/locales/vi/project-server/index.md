# Cách hoạt động

`shrimply-project-server` lưu trữ các dự án Shrimply chia sẻ, lịch sử phiên bản, phương tiện định địa chỉ theo nội dung và các phiên ghi hình trực tiếp qua gRPC trên HTTP/2 (giao thức 6, cổng mặc định `27486`).

- **`GET /v1`** trả về phiên bản giao thức, phiên bản bản dựng, mã sửa đổi Git và tên máy chủ để kiểm tra tính tương thích trước khi đăng nhập.
- **Khám phá mạng LAN** quảng bá `_shrimply._tcp.local.` qua DNS-SD trên các địa chỉ không phải loopback trừ khi đặt `SHRIMPLY_PROJECT_SERVER_DISCOVERY=0`.
- **Lưu trữ** giữ siêu dữ liệu, các phiên bản và tệp văn bản nhúng trong một cơ sở dữ liệu SQLite duy nhất, còn phương tiện nhị phân đã khử trùng lặp được lưu trong `<database>.blobs/<sha256>` (tải lên phân đoạn có thể tiếp tục, đọc theo dải byte, chia sẻ dữ liệu đỉnh dạng sóng). **Xóa bộ nhớ đệm** sẽ xóa phương tiện đã tải về cục bộ và các tài nguyên Ebi.

## Dự án chia sẻ

Chọn [máy chủ dự án](install.md) của bạn trong mục **Vị trí** khi tạo dự án, hoặc mở một dự án chia sẻ có sẵn từ trình khởi chạy. Những người cộng tác giữ con trỏ phát và vùng chọn độc lập; các chỉnh sửa không chồng chéo sẽ tự động hợp nhất vào phiên bản mới nhất, trong khi các chỉnh sửa trực tiếp yêu cầu kết nối đến máy chủ.

Sử dụng **Lưu thành** để xuất ra tệp `.shrimp` cục bộ cùng thư mục `.media` liền kề (hãy di chuyển cả hai cùng nhau). Kết xuất các nguồn Blender và Manim thành tệp phương tiện trước khi nhập vào dự án chia sẻ. Máy chủ cũng chuyển tiếp các luồng ghi hình trực tiếp dùng chung và bản ghi từ xa giữa các máy đang kết nối theo yêu cầu.

## Lịch sử phiên bản

Mỗi lần xuất bản chỉnh sửa sẽ tạo ra một phiên bản (revision). Hãy nâng cấp Shrimply và máy chủ dự án cùng lúc. Trỏ đến một dự án chia sẻ trong CLI bằng cú pháp `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Bỏ `--dry-run` để xuất bản phiên bản đã khôi phục làm phiên bản mới nhất (`--expected-head` sẽ từ chối khôi phục nếu có chỉnh sửa mới hơn đã xuất hiện).

## Tệp văn bản trong dự án

Dự án có thể nhúng các tập lệnh và dữ liệu văn bản theo đường dẫn phân biệt chữ hoa/thường (tối đa 512 tệp, mỗi tệp 256 KiB, tổng cộng 2 MiB). Cơ chế kiểm tra mã băm ngăn các thao tác ghi cũ ghi đè lên các chỉnh sửa đồng thời:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Các tập lệnh Ebi nhúng sẽ phân giải các lệnh nhập tương đối trong cây tệp của dự án; các tài nguyên HTTP từ xa được tập lệnh Ebi chia sẻ tải về sẽ được ghim trên máy chủ cho mọi cộng tác viên.
