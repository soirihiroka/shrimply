# OpenTimelineIO

Mở tệp dòng thời gian `.otio` thuần (`Timeline.1` / `Stack.1`) và chọn kích thước
khung hình cùng tốc độ khung hình trong hộp thoại nhập. Hãy chọn khớp với thiết
lập chuỗi gốc để có thời gian chính xác nhất. Xem
[Nhập dự án](../import.md#media-handling-on-import) để biết cách xử lý MKV và WebM.

Chỉ các hàng **Hỗ trợ** và **Gần đúng** bên dưới được chuyển đổi; mọi thứ khác
đều bị bỏ qua.

| Tính năng OTIO | Trạng thái | Kết quả nhận được |
| --- | --- | --- |
| Tên dự án | Hỗ trợ | Lấy từ tên dòng thời gian, dự phòng theo tên tệp `.otio`. |
| Kích thước khung hình và tốc độ khung hình | Không nhập | Chọn trong hộp thoại nhập (lược đồ OTIO cốt lõi không lưu các thông số này). |
| Rãnh video và âm thanh | Hỗ trợ | Giữ nguyên thứ tự rãnh và trạng thái bật/tắt. Các loại rãnh không được hỗ trợ bị bỏ qua. |
| Clip và khoảng trống (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Hỗ trợ | Vị trí cắt cộng dồn thời gian nguồn và làm tròn theo lưới khung hình đầu ra. Clip ngắn hơn một khung hình bị bỏ qua; khoảng trống ở cuối có thể không kéo dài dòng thời gian. |
| Cắt tỉa nguồn và mã thời gian phương tiện | Hỗ trợ | Dùng `source_range`, hoặc `available_range` nếu thiếu, trừ đi mã thời gian bắt đầu của `available_range`. |
| Phương tiện cục bộ (`ExternalReference.1`) | Hỗ trợ | Hỗ trợ đường dẫn tuyệt đối, đường dẫn tương đối với tệp `.otio` và URL `file:`. Dùng tham chiếu phương tiện đang hoạt động khi có nhiều tham chiếu. Tệp cục bộ ngoại tuyến giữ nguyên đường dẫn để liên kết lại. |
| Ngăn xếp và rãnh lồng nhau | Gần đúng | Trở thành chuỗi thu gọn có thể chỉnh sửa kèm phần cắt tỉa đã áp dụng. Chỉ phát loại phương tiện khớp với rãnh cha. |
| Chuyển cảnh mờ dần SMPTE (`Transition.1`) | Gần đúng | Trở thành chuyển cảnh mờ dần căn giữa tại hai clip tiếp giáp, hoặc hiệu ứng hiện dần/mờ dần ở mép clip. Độ lệch bất đối xứng được xấp xỉ và thời lượng có thể bị giới hạn theo các clip liền kề. |
| Phát tốc độ không đổi (`LinearTimeWarp.1`) | Gần đúng | Các hiệu ứng thay đổi tốc độ tuyến tính khác 0 đang bật trên clip có tệp nguồn sẽ đổi tốc độ phát mà vẫn giữ độ dài đoạn dựng. Nếu có nhiều hiệu ứng trên một clip, chỉ hiệu ứng cuối cùng có tác dụng. |
| Màu đặc Kdenlive (`GeneratorReference.1`) | Hỗ trợ | `kdenlive:SolidColor` trên rãnh video trở thành nền màu đặc của Shrimply. |
| Clip bị tắt | Không nhập | Được giữ lại dưới dạng khoảng trống. |
| Phương tiện bị thiếu, URL từ xa, chuỗi ảnh và các trình tạo khác | Không nhập | Được giữ lại dưới dạng khoảng trống. |
| Khung hình đóng băng (tốc độ 0), biến thiên tốc độ và hiệu ứng khác | Không nhập | Bị bỏ qua. |
| Hiệu ứng chuyển cảnh không phải dạng mờ dần | Không nhập | Trở thành vết cắt thẳng. |
| Điểm đánh dấu và mã thời gian bắt đầu dòng thời gian | Không nhập | Bị bỏ qua. |
| Gói OTIO (`.otioz`, `.otiod`) | Không nhập | Không chấp nhận; hãy xuất dòng thời gian `.otio` thuần kèm các tệp phương tiện riêng lẻ. |
