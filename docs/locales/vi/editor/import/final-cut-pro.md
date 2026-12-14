# Final Cut Pro

Mở tệp xuất Final Cut Pro XML (`.fcpxml`) hoặc gói (`.fcpxmld`). Nếu hộp thoại
chọn tệp mở `.fcpxmld` dưới dạng thư mục, hãy chọn `Info.fcpxml` bên trong đó.
Trong Final Cut Pro, kích hoạt dòng thời gian và chọn **File → Export XML**.
Với định dạng Final Cut Pro 7 XML cũ (`.xml`, gốc `xmeml`), xem
[Adobe Premiere Pro](premiere.md). Xem
[Nhập dự án](../import.md#media-handling-on-import) để biết cách xử lý MKV và WebM.

Chỉ các hàng **Hỗ trợ** và **Gần đúng** bên dưới được chuyển đổi; mọi thứ khác
đều bị bỏ qua.

| Tính năng Final Cut Pro | Trạng thái | Kết quả nhận được |
| --- | --- | --- |
| Chọn dự án | Gần đúng | Chỉ dòng thời gian dự án đầu tiên trong tệp xuất được nhập. Hãy xuất từng dự án một để tạo các dự án Shrimply riêng biệt. |
| Tên dự án, kích thước khung hình và tốc độ khung hình | Hỗ trợ | Tên dự án lấy từ phần tử dự án (dự phòng theo tên tệp); kích thước khung hình và tốc độ khung hình lấy từ định dạng chuỗi (hoặc tên định dạng định sẵn), dự phòng theo mặc định của Shrimply khi không có. |
| Storyline, clip liên kết và khoảng trống | Hỗ trợ | Storyline chính, storyline phụ, làn liên kết và khoảng trống bắt đầu từ 0 theo `tcStart`. Các vết cắt nhỏ hơn một khung hình được căn vào lưới khung hình; các đoạn ngắn hơn một khung hình bị bỏ qua. |
| Clip video, ảnh tĩnh và âm thanh | Hỗ trợ | Clip có tệp nguồn giữ nguyên phần cắt tỉa, đoạn cắt âm thanh tách rời, lựa chọn luồng, trạng thái bật/tắt và nhóm video/âm thanh. Rãnh âm thanh được tách theo làn và vai trò. |
| Tham chiếu phương tiện và proxy | Hỗ trợ | Phân giải URL `file:` và đường dẫn tương đối với thư mục XML. Ưu tiên phương tiện gốc và dự phòng sang proxy khi không có đường dẫn gốc. Tệp cục bộ ngoại tuyến giữ nguyên đường dẫn để liên kết lại. |
| Clip tổng hợp và clip đồng bộ | Gần đúng | Được làm phẳng thành các clip có thể chỉnh sửa trên dòng thời gian. Các điều chỉnh hình ảnh ở cấp vùng chứa bị bỏ qua. |
| Clip đa góc quay (Multicam) | Gần đúng | Được làm phẳng thành các góc quay đã chọn rõ ràng. Các clip không chọn góc quay cụ thể bị bỏ qua. |
| Audition | Gần đúng | Chỉ clip đang hoạt động được nhập. |
| Căn chỉnh không gian và biến đổi | Gần đúng | Giữ nguyên thiết lập tĩnh fit, fill, none, tỷ lệ, vị trí, điểm neo và xoay trên clip phương tiện. Hoạt ảnh có khung hình chính được rút gọn thành giá trị tĩnh; điều chỉnh trên vùng chứa hoặc tiêu đề bị bỏ qua. |
| Độ mờ đục và chế độ hòa trộn | Gần đúng | Giữ nguyên độ mờ đục tĩnh trên clip phương tiện; mọi chế độ hòa trộn đều trở thành Normal. |
| Âm lượng clip và kênh âm thanh | Gần đúng | Giữ nguyên âm lượng tĩnh theo dB (bao gồm độ lợi của vùng chứa); âm thanh bị tắt tiếng khi mọi kênh hoặc vai trò đều bị tắt. Âm lượng có hoạt ảnh được rút gọn thành giá trị tĩnh. |
| Phụ đề và tiêu đề | Gần đúng | Giữ nguyên thời gian và văn bản có thể chỉnh sửa theo kiểu mặc định của Shrimply (phụ đề được nhóm theo vai trò; tiêu đề thành clip văn bản). Tiêu đề không có văn bản bị bỏ qua. |
| Điểm đánh dấu và điểm đánh dấu chương | Gần đúng | Trở thành ghi chú với văn bản và thời lượng tương ứng (tối thiểu một khung hình). |
| Hiệu ứng chuyển cảnh | Không nhập | Trở thành vết cắt thẳng. |
| Thay đổi thời lượng (`timeMap`, `conform-rate`) | Không nhập | Bị bỏ qua. |
| Hiệu ứng, mặt nạ, chỉnh màu, trình tạo và mẫu Motion | Không nhập | Bị bỏ qua. |
