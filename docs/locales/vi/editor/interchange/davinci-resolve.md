# DaVinci Resolve

Shrimply nhập dự án DaVinci Resolve gốc (`.drp`, xuất từ Project Manager) và
dòng thời gian (`.drt`, xuất từ dòng thời gian đang chọn). Để giữ được nhiều
hiệu ứng, điểm đánh dấu và tốc độ hơn—hoặc để xuất bản dựng ngược lại sang
DaVinci Resolve—hãy dùng [OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`),
[Final Cut Pro 7 XML](premiere.md) (`.xml`), hoặc [CMX 3600 EDL](edl.md)
(`.edl`). Xem [Trao đổi dòng thời gian](../interchange.md#media-handling) để
biết cách xử lý đường dẫn phương tiện và tệp MKV/WebM.

## Nhập (`.drp` / `.drt`)

Chỉ các hàng **Hỗ trợ** và **Gần đúng** bên dưới được chuyển đổi; mọi thứ khác
đều bị bỏ qua.

| Tính năng DaVinci Resolve | Trạng thái | Kết quả nhận được |
| --- | --- | --- |
| Chọn dòng thời gian | Gần đúng | Dùng dòng thời gian đang hoạt động nếu xác định được, nếu không sẽ dùng dòng thời gian đầu tiên. Hãy xuất từng tệp `.drt` riêng lẻ để nhập các dòng thời gian khác. |
| Tên dự án, tốc độ khung hình và kích thước khung hình | Hỗ trợ | Lấy từ dòng thời gian (tên dự án dự phòng theo tên dự án Resolve). |
| Rãnh video và âm thanh | Hỗ trợ | Được nhập theo đúng thứ tự. |
| Cờ trạng thái rãnh (hiển thị, tắt tiếng, khóa, định tuyến) | Không nhập | Bị bỏ qua. |
| Clip, vị trí cắt, khoảng trống, phần cắt tỉa và trạng thái bật/tắt clip | Hỗ trợ | Giữ nguyên vị trí tương đối so với đầu dòng thời gian, phần cắt tỉa nguồn, chỉ số luồng, tốc độ khung hình phương tiện và trạng thái bật/tắt clip. |
| Clip chồng lấn | Gần đúng | Được chuyển sang các rãnh liền kề. |
| Tham chiếu phương tiện dạng tệp | Hỗ trợ | Đường dẫn cục bộ được phân giải và tệp ngoại tuyến giữ nguyên đường dẫn để liên kết lại. Các clip không có nguồn dạng tệp bị bỏ qua. |
| Clip tổng hợp và dòng thời gian lồng nhau | Gần đúng | Trở thành chuỗi thu gọn. Dòng thời gian lồng nhau có tốc độ khung hình hoặc kích thước khung hình khác được điều chỉnh theo dự án chứa nó; clip ngắn hơn một khung hình đầu ra sau khi điều chỉnh bị bỏ qua. |
| Hiệu ứng chuyển cảnh (`Sm2TiTransition`) | Gần đúng | Chuyển cảnh video và âm thanh giữa hai clip tiếp giáp trở thành chuyển cảnh cắt tương ứng của Shrimply; chuyển cảnh ở mép trở thành hiệu ứng hiện dần hoặc mờ dần. |
| Phụ đề (`SubtitleTrackVec`) | Gần đúng | Các mục phụ đề văn bản thuần được nhập thành phụ đề Shrimply với kiểu mặc định; các mục phụ đề không đọc được bị bỏ qua. |
| Thay đổi thời lượng và tốc độ | Không nhập | Bị bỏ qua; clip phát ở tốc độ bình thường. Xuất `.otio` hoặc `.fcpxml` từ Resolve để truyền các thay đổi tốc độ. |
| Hiệu ứng, tiêu đề và tổ hợp Fusion, cùng chỉnh màu | Không nhập | Bị bỏ qua. |
| Điểm đánh dấu clip | Không nhập | Bị bỏ qua. Xuất `.otio`, `.fcpxml` hoặc `.xml` từ Resolve để truyền điểm đánh dấu. |
| Hiệu ứng và định tuyến âm thanh Fairlight | Không nhập | Bị bỏ qua. |

## Xuất sang DaVinci Resolve

Shrimply không ghi cơ sở dữ liệu `.drp` hay `.drt` gốc. Để gửi một dòng thời
gian Shrimply sang DaVinci Resolve, hãy xuất một trong các định dạng trao đổi
được Resolve hỗ trợ dưới mục **Xuất → Loại tệp**:

- **[Final Cut Pro XML](final-cut-pro.md)** (`.fcpxml`) — Độ trung thực tổng
  thể tốt nhất cho khung hình chính, biến đổi, cắt khung, chế độ hòa trộn, thay
  đổi tốc độ, tiêu đề, phụ đề và các hiệu ứng phổ biến.
- **[Final Cut Pro 7 XML](premiere.md)** (`.xml`) — Lựa chọn tốt cho dòng thời
  gian tốc độ số nguyên hoặc NTSC có nhóm A/V liên kết và khung hình chính.
- **[OpenTimelineIO](otio.md)** (`.otio`) — Cấu trúc dựng gọn gàng, chuỗi thu
  gọn, tốc độ không đổi và điểm đánh dấu.
- **[CMX 3600 EDL](edl.md)** (`.edl`) — Cắt một rãnh, chuyển cảnh hòa tan và
  điểm đánh dấu cho quy trình conform truyền thống.
