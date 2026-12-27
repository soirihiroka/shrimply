# Adobe Premiere Pro

Shrimply nhập dự án Premiere Pro gốc (`.prproj`) cùng tệp Final Cut Pro 7 XML
cũ (`.xml`, gốc `xmeml`), và xuất FCP7 XML (`.xml`) cho Premiere Pro. Trong
Premiere Pro, chọn **File → Export → Final Cut Pro XML** để xuất một chuỗi
(xem
[hướng dẫn xuất XML của Adobe](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
Các tệp `xmeml` cũ từ các trình dựng khác, bao gồm DaVinci Resolve, áp dụng cùng
các quy tắc này. Xem [Trao đổi dòng thời gian](../interchange.md#media-handling)
để biết cách xử lý đường dẫn phương tiện và tệp MKV/WebM.

## Nhập

Chỉ các hàng **Hỗ trợ** và **Gần đúng** bên dưới được chuyển đổi; mọi thứ khác
đều bị bỏ qua.

| Tính năng Premiere Pro | Trạng thái | Kết quả nhận được |
| --- | --- | --- |
| Chọn chuỗi | Gần đúng | Chỉ chuỗi đầu tiên trong tệp được nhập. Hãy xuất một chuỗi riêng ra XML để chọn chuỗi khác. |
| Tên dự án, tốc độ khung hình và kích thước khung hình | Hỗ trợ | Lấy từ chuỗi. Dùng kích thước khung hình mặc định của Shrimply nếu thiếu kích thước. |
| Rãnh video và âm thanh | Hỗ trợ | Giữ nguyên thứ tự rãnh và trạng thái bật/tắt tiếng. |
| Rãnh stereo tách kênh (`.xml`) | Hỗ trợ | Các cặp rãnh kênh stereo do Premiere xuất ra được ghép lại thành một rãnh duy nhất. |
| Clip, vết cắt, khoảng trống, cắt tỉa, chỉ số luồng và trạng thái bật/tắt clip | Hỗ trợ | Các clip video, ảnh và âm thanh có tệp nguồn giữ nguyên phạm vi dòng thời gian, cắt tỉa nguồn, thời lượng, chỉ số luồng (`.xml`), nhóm A/V liên kết (`.xml`) và trạng thái bật/tắt tiếng. |
| Clip chồng lấn | Gần đúng | Được chuyển sang các rãnh liền kề. |
| Đường dẫn phương tiện cục bộ | Hỗ trợ | Được phân giải từ dự án hoặc XML. Định dạng `.prproj` gốc cũng dự phòng theo đường dẫn tương đối đã lưu khi dự án và phương tiện được di chuyển cùng nhau. Tệp ngoại tuyến giữ nguyên đường dẫn để liên kết lại. |
| Tốc độ không đổi, phát ngược và đóng băng | Gần đúng | Tốc độ phát xuôi, phát ngược và khung hình đóng băng được nhập trong cả `.prproj` và `.xml` (`Time Remap`). Biến thiên tốc độ bị bỏ qua. |
| Hiệu ứng chuyển cảnh | Gần đúng | Chuyển cảnh cắt (Mờ chéo, Mờ qua màu, Quét màn, Mống mắt, Quét đồng hồ, Trượt, Đẩy, Thu phóng, Xoay tròn, Lật, làm mờ chéo âm thanh) và hiệu ứng làm mờ ở mép được xấp xỉ trong cả `.prproj` và `.xml`. |
| Biến đổi, cắt khung, độ mờ đục và chế độ hòa trộn (`.xml`) | Gần đúng | Basic Motion (vị trí, tỷ lệ, xoay, điểm neo), Crop, Độ mờ đục (bao gồm khung hình chính) và chế độ hòa trộn `<compositeMode>` được nhập từ `.xml`. Bị bỏ qua trong `.prproj`. |
| Mức âm thanh, pan và bộ lọc phổ biến (`.xml`) | Gần đúng | Mức âm thanh, Pan âm thanh (bao gồm khung hình chính) và các bộ lọc video/âm thanh được nhận diện được xấp xỉ từ `.xml`. Bị bỏ qua trong `.prproj`. |
| Chuỗi lồng nhau, nền màu, thanh màu và tiêu đề văn bản (`.xml`) | Gần đúng | Các mục `<sequence>` lồng nhau trở thành chuỗi thu gọn; trình tạo Color Matte, Bars và Text trở thành nền hoặc clip văn bản có thể chỉnh sửa trong `.xml`. Bị bỏ qua trong `.prproj`. |
| Điểm đánh dấu chuỗi và clip (`.xml`) | Gần đúng | Điểm đánh dấu chuỗi trở thành ghi chú khớp màu; điểm đánh dấu clip gắn vào clip trong `.xml`. Bị bỏ qua trong `.prproj`. |
| Clip đa góc quay, rãnh dữ liệu, phụ đề và định tuyến bộ trộn | Không nhập | Bị bỏ qua. |

## Xuất

Chọn **Final Cut Pro 7 XML (`.xml`)** trong **Xuất → Loại tệp**. Yêu cầu tốc độ
khung hình số nguyên hoặc NTSC.

| Tính năng Shrimply | Trạng thái | Premiere Pro nhận được gì |
| --- | --- | --- |
| Thiết lập chuỗi, rãnh, vết cắt, cắt tỉa và chỉ số luồng | Hỗ trợ | Kích thước khung hình, tốc độ, rãnh video/âm thanh, trạng thái bật/tắt rãnh và clip, nhóm A/V liên kết (`<link>`) và chỉ số luồng `<sourcetrack>`. |
| Tốc độ không đổi, phát ngược và đóng băng | Hỗ trợ | Được xuất dưới dạng `Time Remap` (tỷ lệ phần trăm `speed` và cờ `reverse`). Biến thiên tốc độ bị bỏ qua. |
| Chuyển cảnh cắt và làm mờ ở mép | Gần đúng | Chuyển cảnh cắt giữa hai clip tiếp giáp và hiệu ứng hiện/mờ clip được xuất thành các phần tử `<transitionitem>`. |
| Biến đổi, cắt khung, độ mờ đục và chế độ hòa trộn | Gần đúng | Basic Motion (tỷ lệ, xoay, tâm, điểm neo), Crop và Độ mờ đục được xuất kèm khung hình chính; chế độ hòa trộn được xuất qua `<compositeMode>`. |
| Bộ hiệu chỉnh hình ảnh và âm thanh | Gần đúng | Các bộ hiệu chỉnh video được nhận diện (làm mờ, làm nét, tối góc, đảo ngược, phát sáng, khóa sắc độ/độ sáng, cân chỉnh/phân loại màu, LUT, gương, điểm ảnh hóa, phân mức màu, ngưỡng, chạm nổi, phát hiện cạnh, méo ống kính, hạt phim, đổ bóng) và bộ hiệu chỉnh âm thanh (bộ lọc thông thấp/thông cao, cao độ, EQ, bộ nén, bộ giới hạn, cổng nhiễu, tiếng vọng, hợp xướng, rung âm, vang, méo tiếng, độ lớn âm thanh) được xuất thành nút `<filter>` kèm tham số có khung hình chính. |
| Độ lợi và pan âm thanh | Gần đúng | Độ lợi gộp của clip và rãnh được xuất thành Audio Levels (kèm khung hình chính); pan được xuất thành Audio Pan (kèm khung hình chính). |
| Trình tạo và clip văn bản | Gần đúng | Các clip Màu đặc, Mẫu thử nghiệm, Nhiễu trắng và Văn bản được xuất thành phần tử `<generatoritem>`. |
| Chuỗi thu gọn | Gần đúng | Được xuất thành các mục `<sequence>` lồng nhau bên trong `<clipitem>`. |
| Ghi chú dòng thời gian và điểm đánh dấu clip | Gần đúng | Được xuất thành các phần tử `<marker>` khớp màu cho chuỗi và clip. |
| Phụ đề và mặt nạ hiệu ứng | Không xuất | Bị bỏ qua; hãy xuất phụ đề riêng qua [Xuất](../export.md#captions-and-plain-text). |
