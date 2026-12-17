# Google AI

Kết nối khóa API Google AI để chạy các clip Tạo video và Tạo âm thanh trên đám
mây mà không cần tự lưu trữ [Máy chủ tính toán](../../servers/compute-server.md)
cục bộ. Với các tính năng giọng nói, phân vùng, theo dõi camera 3D, OCR và tạo
nội dung cục bộ tự lưu trữ, hãy xem [AI cục bộ](local-ai.md).

## Cấu hình khóa API

Mở **Cài đặt → Tích hợp → Google AI** và dán khóa API Google AI, hoặc đặt biến
môi trường `GEMINI_API_KEY` trước khi khởi chạy Shrimply. Sau khi cấu hình khóa,
Shrimply sẽ tự động truy vấn các mô hình tạo video và âm thanh Google AI hiện
có.

## Tạo video và âm thanh

Trên một rãnh video hoặc âm thanh, chọn **Thêm → Thêm clip… → Tạo video** hoặc
**Tạo âm thanh**. Chọn một mô hình Google AI trong tab Hiệu ứng của bảng thuộc
tính, nhập lời nhắc và các clip phương tiện tham chiếu (nếu có), rồi nhấp **Tạo**
(**Tạo lại** sẽ thay thế clip đã tạo).
