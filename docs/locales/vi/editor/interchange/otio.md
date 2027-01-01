# OpenTimelineIO

Shrimply nhập và xuất các dòng thời gian `.otio` thuần (`Timeline.1` /
`Stack.1`). Khi nhập, chọn kích thước khung hình và tốc độ khung hình trong hộp
thoại nhập (hãy chọn khớp với thiết lập chuỗi gốc để có thời gian chính xác
nhất). Xem [Trao đổi dòng thời gian](../interchange.md#media-handling) để biết
cách xử lý đường dẫn phương tiện và tệp MKV/WebM.

Chỉ các hàng **Hỗ trợ** và **Gần đúng** được truyền qua lại; mọi thứ khác đều
bị bỏ qua.

| Tính năng OTIO | Nhập | Xuất | Ghi chú |
| --- | --- | --- | --- |
| Tên dự án | Hỗ trợ | Hỗ trợ | Được lưu làm tên dòng thời gian (khi nhập dự phòng theo tên tệp `.otio`). |
| Kích thước khung hình và tốc độ khung hình | Không nhập | Gần đúng | OTIO cốt lõi không lưu kích thước khung hình; khi xuất ghi tốc độ khung hình của dự án vào giá trị `RationalTime.1`, còn khi nhập cho phép bạn chọn kích thước khung hình và tốc độ khung hình. |
| Rãnh video và âm thanh | Hỗ trợ | Hỗ trợ | Thứ tự rãnh, trạng thái bật/tắt và siêu dữ liệu độ lợi rãnh của Shrimply được truyền theo cả hai chiều. |
| Clip, clip bị tắt và khoảng trống (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Hỗ trợ | Hỗ trợ | Vết cắt, cắt tỉa, trạng thái tắt và khoảng trống được truyền gọn gàng. Quá trình nhập căn theo lưới khung hình đầu ra và bỏ qua các clip ngắn hơn một khung hình. |
| Cắt tỉa nguồn và mã thời gian phương tiện | Hỗ trợ | Hỗ trợ | Dùng `source_range` và `available_range`. |
| Phương tiện cục bộ (`ExternalReference.1`) | Hỗ trợ | Hỗ trợ | Hỗ trợ đường dẫn tuyệt đối, đường dẫn tương đối và URL `file:`. Tệp cục bộ ngoại tuyến giữ nguyên đường dẫn để liên kết lại khi nhập. |
| Ngăn xếp và rãnh lồng nhau | Gần đúng | Gần đúng | Chuỗi thu gọn được truyền thành các nút `Stack.1` lồng nhau kèm phần cắt tỉa đã áp dụng. |
| Hiệu ứng chuyển cảnh (`Transition.1`) | Gần đúng | Gần đúng | Chuyển cảnh hòa tan (`SMPTE_Dissolve`), chuyển cảnh có tên (`Custom_Transition`) và làm mờ ở mép được truyền giữa hai clip tiếp giáp hoặc ở mép clip. |
| Tốc độ không đổi, phát ngược và đóng băng (`LinearTimeWarp.1`, `FreezeFrame.1`) | Gần đúng | Hỗ trợ | Tốc độ không đổi, phát ngược và khung hình đóng băng được truyền qua các hiệu ứng thời gian tiêu chuẩn của OTIO. |
| Trình tạo (`GeneratorReference.1`) | Gần đúng | Gần đúng | Màu đặc (`kdenlive:SolidColor`), thanh màu SMPTE (`SMPTEBars`), nhiễu trắng (`WhiteNoise`) và văn bản Shrimply (`shrimply:Text`) được truyền theo cả hai chiều. |
| Điểm đánh dấu clip và dòng thời gian (`Marker.2`) | Gần đúng | Gần đúng | Điểm đánh dấu clip gắn vào clip; ghi chú dòng thời gian được truyền thành điểm đánh dấu cấp ngăn xếp kèm tên màu. |
| Siêu dữ liệu clip Shrimply | Gần đúng | Gần đúng | Độ mờ đục tĩnh, chế độ hòa trộn, độ lợi, pan và chỉ số luồng được khứ hồi qua `metadata.shrimply`. |
| Biến đổi, cắt khung, khung hình chính, hiệu ứng hình ảnh/âm thanh và phụ đề | Không nhập | Không xuất | Bị bỏ qua; hãy dùng [Final Cut Pro XML](final-cut-pro.md), [Kdenlive](kdenlive.md) hoặc [FCP7 XML](premiere.md) cho hiệu ứng và khung hình chính. |
| Gói OTIO (`.otioz`, `.otiod`) | Không nhập | Không xuất | Chỉ chấp nhận tệp `.otio` thuần kèm các tệp phương tiện cục bộ riêng lẻ. |
