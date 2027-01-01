# AI cục bộ

Shrimply chạy cục bộ mà không cần bật bất kỳ dịch vụ AI nào. Các công cụ tùy
chọn về giọng nói, tạo nội dung, phân vùng, theo dõi camera và OCR chạy trên một
[Máy chủ tính toán](../../servers/compute-server.md) tự lưu trữ. Để tạo video và
âm thanh trên đám mây mà không cần tự vận hành máy chủ GPU, hãy xem
[Google AI](google-ai.md).

## Kết nối Máy chủ suy luận

Chạy một [Máy chủ tính toán](../../servers/compute-server.md) và thêm URL của nó
(chẳng hạn `http://127.0.0.1:27487`) trong **Cài đặt → Máy chủ → Máy chủ suy
luận**, sau đó chọn thiết bị đang hoạt động trong mục **Tính toán**.

## Giọng nói và lời thoại

| Công cụ | Cách sử dụng | Hệ thống xử lý |
| --- | --- | --- |
| Chép lời | Nhấp chuột phải vào một clip âm thanh hoặc rãnh âm thanh trên dòng thời gian rồi chọn **Chép lời** để tạo [phụ đề](../media.md#captions) có mốc thời gian. | Máy chủ suy luận (CUDA hoặc CPU) |
| Chuyển văn bản thành giọng nói | Trên một rãnh âm thanh, chọn **Thêm → Thêm clip… → Chuyển văn bản thành giọng nói**, chọn mô hình và clip tham chiếu tùy chọn trong Hiệu ứng, rồi nhấp **Tạo**. | Máy chủ suy luận (CUDA hoặc CPU) |
| Tạo giọng nói | Chọn các clip phụ đề (hoặc nhấp chuột phải vào rãnh phụ đề) rồi chọn **Tạo giọng nói** để tổng hợp âm thanh khớp với thời lượng của từng phụ đề. | Máy chủ suy luận (CUDA hoặc CPU) |
| Đổi giọng | Thêm [bộ chỉnh sửa](../effects.md#modifier-catalog) âm thanh Đổi giọng vào một clip âm thanh và chọn mô hình giọng nói Pneuma. | Máy chủ suy luận (CUDA hoặc CPU) |

## Tạo video và âm thanh

Trên một rãnh video hoặc âm thanh, chọn **Thêm → Thêm clip… → Tạo video** hoặc
**Tạo âm thanh**. Chọn một mô hình Máy chủ suy luận (CUDA) trong tab Hiệu ứng
của bảng thuộc tính, nhập lời nhắc và các clip phương tiện tham chiếu (nếu có),
rồi nhấp **Tạo** (**Tạo lại** sẽ thay thế clip đã tạo).

## Phân vùng, theo dõi và OCR

| Công cụ | Cách sử dụng | Hệ thống xử lý |
| --- | --- | --- |
| Segment Anything 2 | Thêm [bộ chỉnh sửa](../effects.md#three-ways-to-mask) raster Segment Anything 2 (hoặc Tô trong suốt), đặt các điểm tiền cảnh/hậu cảnh hoặc khung chọn trên khung xem trước rồi nhấp **Phân tích**. | Máy chủ suy luận (CUDA hoặc CPU) |
| Theo dõi camera 3D | Trên một [Cảnh 3D, tệp `.obj` hoặc clip Gaussian Splatting](../media.md#3d-content), đổi **Nguồn máy quay** từ Tùy chỉnh sang một rãnh hình ảnh, chọn COLMAP hoặc VGGT-SLAM rồi nhấp **Phân tích**. | Máy chủ suy luận (COLMAP: CUDA/CPU; VGGT-SLAM: CUDA) |
| Chọn văn bản trên khung xem trước | Tạm dừng phát, nhấp Chọn văn bản trên [thanh công cụ bên trái khung xem trước](../index.md#preview-tool-rail) rồi kéo qua văn bản trong khung hình video để sao chép (<kbd>Ctrl+C</kbd> / <kbd>⌘C</kbd>). | Máy chủ suy luận (CUDA hoặc CPU) |
