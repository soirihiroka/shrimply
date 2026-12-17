# Tích hợp

Cấu hình các ứng dụng ngoài, hệ thống AI, bộ giải mã RAW máy quay và tính năng
hoàn thiện mã trong **Cài đặt → Tích hợp** (để cài đặt `shrimply` và `ebi` vào
`PATH` của bạn, xem [CLI](cli.md)):

- [Blender](integrations/blender.md): kết xuất trực tiếp các cảnh `.blend` trên rãnh video và chọn cảnh, lớp hiển thị (view layer) cùng camera trong bảng thuộc tính.
- [Manim](integrations/manim.md): chạy các cảnh Python ManimGL trên dòng thời gian và hiển thị các tham số dưới dạng điều khiển trong bảng thuộc tính.
- [Codec không tự do](integrations/nonfree-codecs.md): giải mã các clip RED R3D (`.r3d`) và Blackmagic RAW (`.braw`) trên máy tính.
- [AI cục bộ](integrations/local-ai.md): chuyển giọng nói thành văn bản và tổng hợp giọng nói, chuyển đổi giọng nói, tạo video và âm thanh, phân vùng SAM 2, theo dõi camera 3D và OCR trên khung xem trước thông qua [Máy chủ suy luận](../servers/compute-server.md) tự lưu trữ.
- [Google AI](integrations/google-ai.md): tạo video và âm thanh trên đám mây bằng khóa API Google AI.
- [GitHub Copilot](integrations/copilot.md): hoàn thiện nội tuyến cho [biểu thức thuộc tính](../ebi/expressions.md) và tệp `.ebi` trong trình chỉnh sửa Mã nguồn.

## Tin cậy nguồn

Các tệp Blender và Manim thực thi mã dưới tài khoản người dùng của bạn, vì vậy
Shrimply yêu cầu phê duyệt trước khi kiểm tra hoặc kết xuất một đường dẫn chưa
được tin cậy:

- **Tin cậy N tệp** phê duyệt đúng các đường dẫn tệp đó cho các lần chỉnh sửa sau này.
- **Tin cậy N thư mục** phê duyệt mọi thứ bên trong các thư mục đó, bao gồm cả các tệp mới tạo.

Các phê duyệt được lưu trong **Cài đặt → Tin cậy** (Nguồn đáng tin cậy), không
lưu bên trong tệp dự án `.shrimp`; di chuyển tệp ra khỏi đường dẫn đáng tin cậy
sẽ khiến hộp thoại xác nhận xuất hiện lại. Sự tin cậy áp dụng cho mọi thứ mà tệp
đó nhập hoặc chạy. Đây không phải môi trường hộp cát (sandbox), nên chỉ phê
duyệt các tệp bạn kiểm soát hoặc tin tưởng.

Các cảnh [Ebi](../ebi/quickstart.md) (`.ebi`) chạy bên trong trình thông dịch bị
giới hạn của Ebi mà không thực thi các chương trình ngoài.
