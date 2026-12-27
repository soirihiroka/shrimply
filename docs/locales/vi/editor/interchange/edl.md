# CMX 3600 EDL

Shrimply xuất danh sách quyết định dựng phim CMX 3600 EDL (`.edl`) cho các quy
trình conform và chỉnh màu truyền thống. Shrimply không nhập tệp `.edl`. Xem
[Trao đổi dòng thời gian](../interchange.md#media-handling) để biết yêu cầu về
đường dẫn phương tiện cục bộ.

## Xuất

Chọn **CMX 3600 EDL (`.edl`)** dưới mục **Xuất → Loại tệp**. Yêu cầu một rãnh
video duy nhất đang bật có phương tiện cục bộ, tối đa 999 sự kiện và tốc độ
khung hình 23.976, 24, 25, 29.97 hoặc 30 fps (mã thời gian không bỏ khung dưới
24 giờ).

| Tính năng Shrimply | Trạng thái | Nội dung tệp EDL |
| --- | --- | --- |
| Một rãnh video đang bật | Hỗ trợ | Một rãnh video (`V`) với số sự kiện tuần tự (`001`–`999`). Nhiều rãnh hoặc rãnh âm thanh sẽ bị từ chối—hãy dùng `.xml`, `.fcpxml`, `.kdenlive` hoặc `.otio` thay thế. |
| Vết cắt, khoảng trống và cắt tỉa nguồn | Hỗ trợ | Mã thời gian vào/ra của nguồn và bản ghi kèm ghi chú `* FROM CLIP NAME:` và URL tệp `* FROM CLIP:`. |
| Chuyển cảnh hòa tan | Gần đúng | Chuyển cảnh giữa hai clip tiếp giáp được xuất thành mã dựng hòa tan (`D`) kèm thời lượng tính bằng khung hình. |
| Tốc độ phát xuôi không đổi | Gần đúng | Tốc độ phát xuôi không đổi khác 1× được xuất thành mục bộ nhớ chuyển động `M2`. Phát ngược, đóng băng và biến thiên tốc độ sẽ bị từ chối. |
| Ghi chú dòng thời gian và điểm đánh dấu clip | Gần đúng | Được xuất thành ghi chú `* LOC:` kèm mã thời gian, tên màu và nội dung. |
| Rãnh hoặc clip bị tắt | Không xuất | Bị bỏ qua. |
| Rãnh âm thanh, luồng thay thế, biến đổi, độ mờ đục, hiệu ứng, trình tạo, tiêu đề, phụ đề và chuỗi thu gọn | Không xuất | Bị bỏ qua (hoặc bị từ chối đối với luồng thay thế); hãy dùng `.fcpxml`, `.xml`, `.kdenlive` hoặc `.otio` cho các dòng thời gian nhiều thành phần hơn. |
