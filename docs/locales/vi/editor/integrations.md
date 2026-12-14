# Tích hợp

Shrimply tích hợp với các ứng dụng ngoài, codec và công cụ phát triển được cấu
hình trong **Cài đặt → Tích hợp**:

- **[Blender](integrations/blender.md)** — kết xuất trực tiếp các cảnh `.blend` trên dòng thời gian.
- **[Manim](integrations/manim.md)** — chạy các cảnh Python ManimGL và hiển thị tham số trong bảng thuộc tính.
- **[Codec không tự do](integrations/nonfree-codecs.md)** — giải mã các clip Blackmagic RAW (`.braw`) và RED (`.r3d`).
- **[GitHub Copilot](integrations/copilot.md)** — gợi ý nội tuyến cho biểu thức thuộc tính và tệp Ebi độc lập trong tab Mã.
- **[CLI](cli.md)** — cài đặt các lệnh `shrimply` và `ebi` vào `PATH` của bạn.

## Tin cậy nguồn

Các tệp Blender và Manim có thể thực thi mã tùy ý dưới quyền tài khoản người dùng
của bạn. Shrimply sẽ hỏi xác nhận trước khi kiểm tra hoặc kết xuất tệp mà bạn
chưa phê duyệt. Các lựa chọn gồm **Hủy**, **Tin cậy N tệp** và **Tin cậy N thư mục**.

- **Tin cậy N tệp** áp dụng cho cả những lần chỉnh sửa sau này tại đúng các đường dẫn đó.
- **Tin cậy N thư mục** áp dụng cho mọi thứ bên trong các thư mục đó, bao gồm cả tệp mới.

Các phê duyệt được lưu trong **Cài đặt → Nguồn đáng tin cậy**, không lưu trong
tệp dự án. Di chuyển tệp ra khỏi đường dẫn đáng tin cậy sẽ khiến hộp thoại xác
nhận xuất hiện lại.

Sự tin cậy mở rộng tới mọi thứ mà tệp đó nhập hoặc chạy — đây không phải môi
trường hộp cát (sandbox). Chỉ phê duyệt các tệp do bạn kiểm soát hoặc từ tác giả
mà bạn tin tưởng.

Các cảnh [Ebi](../ebi/quickstart.md) (`.ebi`) chạy bên trong trình biên dịch bị
giới hạn của Ebi và không thực thi các chương trình ngoài tùy ý.
