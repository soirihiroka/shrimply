# Adobe Premiere Pro

Mở dự án Premiere Pro (`.prproj`) hoặc tệp xuất Final Cut Pro 7 XML cũ
(`.xml`, gốc `xmeml`). Với XML, chọn một chuỗi trong Premiere Pro và chọn
**File → Export → Final Cut Pro XML** (xem
[hướng dẫn xuất XML của Adobe](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
Các tệp xuất `xmeml` cũ từ các trình dựng khác, bao gồm DaVinci Resolve, áp
dụng cùng các quy tắc chuyển đổi này. Xem [Nhập dự án](../import.md#media-handling-on-import) để biết
cách xử lý MKV và WebM.

Chỉ các hàng **Hỗ trợ** và **Gần đúng** bên dưới được chuyển đổi; mọi thứ khác
đều bị bỏ qua.

| Tính năng Premiere Pro | Trạng thái | Kết quả nhận được |
| --- | --- | --- |
| Chọn chuỗi | Gần đúng | Chỉ chuỗi đầu tiên trong tệp được nhập. Hãy xuất một chuỗi riêng ra XML để chọn chuỗi khác. |
| Tên dự án, tốc độ khung hình và kích thước khung hình | Hỗ trợ | Lấy từ chuỗi. Dùng kích thước khung hình mặc định của Shrimply nếu thiếu kích thước. |
| Rãnh video và âm thanh | Hỗ trợ | Giữ nguyên thứ tự rãnh và trạng thái bật/tắt tiếng. |
| Rãnh stereo tách kênh (`.xml`) | Hỗ trợ | Các cặp rãnh kênh stereo do Premiere xuất ra được ghép lại thành một rãnh duy nhất. |
| Clip, vết cắt, khoảng trống, cắt tỉa và trạng thái bật/tắt clip | Hỗ trợ | Các clip video, ảnh và âm thanh có tệp nguồn giữ nguyên phạm vi dòng thời gian, cắt tỉa nguồn, thời lượng và trạng thái bật/tắt tiếng. |
| Clip chồng lấn | Gần đúng | Được chuyển sang các rãnh liền kề. |
| Đường dẫn phương tiện cục bộ | Hỗ trợ | Được phân giải từ dự án hoặc XML. Định dạng `.prproj` gốc cũng dự phòng theo đường dẫn tương đối đã lưu khi dự án và phương tiện được di chuyển cùng nhau. Tệp ngoại tuyến giữ nguyên đường dẫn để liên kết lại. |
| Tốc độ phát xuôi không đổi | Gần đúng | Được giữ nguyên trong `.prproj` gốc; bị bỏ qua trong `.xml`. |
| Hiệu ứng chuyển cảnh | Không nhập | Trở thành vết cắt thẳng. Tệp `.xml` khôi phục vị trí cắt quanh chuyển cảnh từ căn chỉnh chuyển cảnh. |
| Phát ngược, khung hình đóng băng và ánh xạ lại thời gian | Không nhập | Bị bỏ qua. |
| Rãnh dữ liệu và phụ đề | Không nhập | Bị bỏ qua. |
| Chuỗi lồng nhau và clip đa góc quay | Không nhập | Bị bỏ qua. |
| Trình tạo, tiêu đề và đồ họa | Không nhập | Bị bỏ qua. |
| Hiệu ứng, khung hình chính, điểm đánh dấu và định tuyến bộ trộn | Không nhập | Bị bỏ qua. |
