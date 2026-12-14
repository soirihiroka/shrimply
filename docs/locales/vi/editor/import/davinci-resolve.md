# DaVinci Resolve

Mở dự án DaVinci Resolve (`.drp`, xuất từ Project Manager) hoặc dòng thời gian
(`.drt`, xuất từ dòng thời gian đang chọn). Với các cách xuất dòng thời gian khác
từ Resolve, Shrimply cũng chấp nhận
[OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`) và
[Final Cut Pro 7 XML cũ](premiere.md) (`.xml`). Xem
[Nhập dự án](../import.md#media-handling-on-import) để biết cách xử lý MKV và WebM.

Chỉ các hàng **Hỗ trợ** và **Gần đúng** bên dưới được chuyển đổi; mọi thứ khác
đều bị bỏ qua.

| Tính năng DaVinci Resolve | Trạng thái | Kết quả nhận được |
| --- | --- | --- |
| Chọn dòng thời gian | Gần đúng | Dùng dòng thời gian đang hoạt động nếu xác định được, nếu không sẽ dùng dòng thời gian đầu tiên. Hãy xuất từng tệp `.drt` riêng lẻ để nhập các dòng thời gian khác. |
| Tên dự án, tốc độ khung hình và kích thước khung hình | Hỗ trợ | Lấy từ dòng thời gian (tên dự án dự phòng theo tên dự án Resolve). |
| Rãnh video và âm thanh | Hỗ trợ | Được nhập theo đúng thứ tự. |
| Cờ trạng thái rãnh (hiển thị, tắt tiếng, khóa, định tuyến) | Không nhập | Bị bỏ qua. |
| Clip, vị trí cắt, khoảng trống và phần cắt tỉa nguồn | Hỗ trợ | Giữ nguyên vị trí tương đối so với đầu dòng thời gian, phần cắt tỉa nguồn, chỉ số luồng và tốc độ khung hình phương tiện. |
| Clip chồng lấn | Gần đúng | Được chuyển sang các rãnh liền kề. |
| Tham chiếu phương tiện dạng tệp | Hỗ trợ | Đường dẫn cục bộ được phân giải và tệp ngoại tuyến giữ nguyên đường dẫn để liên kết lại. Các clip không có nguồn dạng tệp bị bỏ qua. |
| Clip tổng hợp và dòng thời gian lồng nhau | Gần đúng | Trở thành chuỗi thu gọn. Dòng thời gian lồng nhau có tốc độ khung hình hoặc kích thước khung hình khác được điều chỉnh theo dự án chứa nó; clip ngắn hơn một khung hình đầu ra sau khi điều chỉnh bị bỏ qua. |
| Thay đổi thời lượng và tốc độ | Không nhập | Bị bỏ qua; clip phát ở tốc độ bình thường. |
| Hiệu ứng chuyển cảnh và mục không phải clip trên dòng thời gian | Không nhập | Bị bỏ qua. |
| Hiệu ứng, tiêu đề và tổ hợp Fusion, cùng chỉnh màu | Không nhập | Bị bỏ qua. |
| Phụ đề | Không nhập | Bị bỏ qua. |
| Điểm đánh dấu clip | Không nhập | Bị bỏ qua. |
| Hiệu ứng và định tuyến âm thanh Fairlight | Không nhập | Bị bỏ qua. |
