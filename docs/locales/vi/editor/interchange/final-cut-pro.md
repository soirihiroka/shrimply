# Final Cut Pro

Shrimply nhập và xuất Final Cut Pro XML (`.fcpxml`), đồng thời mở được cả gói
`.fcpxmld` (chọn `Info.fcpxml` bên trong gói nếu hộp thoại chọn tệp mở gói dưới
dạng thư mục). Trong Final Cut Pro, kích hoạt dòng thời gian và chọn
**File → Export XML**. Với định dạng Final Cut Pro 7 XML cũ (`.xml`, gốc
`xmeml`), xem [Adobe Premiere Pro](premiere.md). Xem
[Trao đổi dòng thời gian](../interchange.md#media-handling) để biết cách xử lý
đường dẫn phương tiện và tệp MKV/WebM.

Chỉ các hàng **Hỗ trợ** và **Gần đúng** được truyền qua lại; mọi thứ khác đều
bị bỏ qua.

| Tính năng Final Cut Pro | Nhập | Xuất | Ghi chú |
| --- | --- | --- | --- |
| Chọn dự án | Gần đúng | Hỗ trợ | Nhập đọc dòng thời gian dự án đầu tiên; xuất ghi dòng thời gian đang hoạt động của Shrimply. |
| Tên dự án, kích thước khung hình và tốc độ khung hình | Hỗ trợ | Hỗ trợ | Mọi tốc độ khung hình hữu tỷ đều được hỗ trợ theo cả hai chiều. |
| Storyline, clip liên kết, làn và khoảng trống | Hỗ trợ | Hỗ trợ | Storyline chính/phụ, làn liên kết và khoảng trống được căn theo lưới khung hình. |
| Clip video, ảnh tĩnh và âm thanh | Hỗ trợ | Hỗ trợ | Clip có tệp nguồn giữ nguyên phần cắt tỉa, đoạn cắt tách rời, lựa chọn luồng (`srcID`), trạng thái bật/tắt và đường dẫn phương tiện cục bộ. Khi nhập, proxy được dùng dự phòng nếu thiếu phương tiện gốc. |
| Clip tổng hợp, đồng bộ, đa góc quay và audition | Gần đúng | Gần đúng | Khi nhập, clip tổng hợp/đồng bộ được làm phẳng, clip đa góc quay dùng góc đã chọn, và audition dùng clip đang hoạt động. Khi xuất, chuỗi thu gọn trở thành các mục `<ref-clip>` tổng hợp của `<media>`. |
| Căn chỉnh không gian, biến đổi và cắt khung | Gần đúng | Gần đúng | Tỷ lệ, vị trí, điểm neo, xoay và cắt tỉa/cắt khung (`adjust-crop`) được truyền kèm đường cong `<keyframeAnimation>` theo cả hai chiều. |
| Độ mờ đục và chế độ hòa trộn | Hỗ trợ | Hỗ trợ | Độ mờ đục tĩnh và có khung hình chính (`adjust-blend`) cùng mọi chế độ hòa trộn tiêu chuẩn được truyền theo cả hai chiều. |
| Thay đổi thời lượng (`timeMap`, `conform-rate`) | Gần đúng | Gần đúng | Tốc độ không đổi, phát ngược và đóng băng được truyền trực tiếp; các đường biến thiên tốc độ chuyển thành khung hình chính tốc độ theo bậc khi nhập và các điểm `<timeMap>` lấy mẫu khi xuất. |
| Hiệu ứng chuyển cảnh (`<transition>`) | Gần đúng | Gần đúng | Chuyển cảnh cắt và làm mờ mép video được truyền trên storyline (`<spine>`); các loại chuyển cảnh được nhận diện ánh xạ theo tên. |
| Âm lượng, làm mờ và pan | Gần đúng | Gần đúng | Âm lượng tĩnh và có khung hình chính theo dB (`adjust-volume`), `fadeIn`/`fadeOut`, cùng `adjust-panner` tĩnh/có khung hình chính được truyền theo cả hai chiều. |
| Bộ lọc video và âm thanh phổ biến | Gần đúng | Gần đúng | Các bộ hiệu chỉnh được nhận diện (làm mờ, làm nét, tối góc, đảo ngược, phát sáng, khóa sắc độ/độ sáng, cân chỉnh/phân loại màu, LUT, gương, điểm ảnh hóa, phân mức màu, ngưỡng, chạm nổi, phát hiện cạnh, méo ống kính, hạt phim, đổ bóng, EQ, bộ lọc thông thấp/thông cao, cao độ, bộ nén, bộ giới hạn, cổng nhiễu, tiếng vọng, hợp xướng, rung âm, vang, méo tiếng, độ lớn âm thanh) được truyền thành hiệu ứng `<filter-video>` / `<filter-audio>` kèm tham số có khung hình chính. Hiệu ứng không nhận diện được và mẫu Motion bị bỏ qua. |
| Trình tạo màu đặc, thanh màu và nhiễu | Gần đúng | Gần đúng | Màu đặc, Thanh màu SMPTE / Mẫu thử nghiệm và Nhiễu trắng được truyền thành các clip trình tạo `<video>`. |
| Tiêu đề | Gần đúng | Gần đúng | Văn bản có thể chỉnh sửa, họ phông chữ, kích thước, màu sắc, in đậm/nghiêng, căn lề và các điều chỉnh hình ảnh được truyền qua `<title>`. |
| Phụ đề | Gần đúng | Gần đúng | Rãnh phụ đề được truyền thành phần tử `<caption>` kèm thời gian, văn bản và vai trò ngôn ngữ. |
| Điểm đánh dấu và điểm đánh dấu chương | Gần đúng | Gần đúng | Điểm đánh dấu clip gắn vào clip; ghi chú dòng thời gian được truyền thành phần tử `<marker>` trên spine. |
