# Dòng thời gian

## Các rãnh

| Rãnh | Chứa |
| --- | --- |
| Video | Cảnh quay, hình ảnh, văn bản, hình khối, bản vẽ Paint, cảnh 3D và clip thủ tục. Các rãnh phía trên vẽ đè lên các rãnh phía dưới. |
| Âm thanh | Nhạc, lời thoại, bản ghi âm và giọng nói được tạo sinh. |
| Phụ đề | Phụ đề có mốc thời gian mà bạn có thể kết xuất vào video hoặc [xuất riêng](export.md#captions-and-plain-text). |
| Ghi chú | Ghi chú mã hóa theo màu trên dòng thời gian, không xuất hiện khi xem trước và khi xuất. |

Nhấp vào <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Thêm"> **Thêm**
ở tiêu đề rãnh (hoặc kéo tệp từ trình quản lý tệp hay Khay phương tiện) để đặt
phương tiện tại vị trí con trỏ phát. Khi nhiều rãnh cùng loại được chọn, tệp
sẽ được thêm vào từng rãnh đó. Các mục mới tạo sẽ dừng lại trước clip kế tiếp trên
rãnh đó.

Để biến phụ đề thành chữ có thể chỉnh sửa, chọn một hoặc nhiều phụ đề, nhấp chuột phải vào một trong số đó và chọn **Chuyển thành clip văn bản**. Mỗi phụ đề đã chọn sẽ chuyển sang một rãnh video mới tương ứng với rãnh nguồn và giữ nguyên thời gian bắt đầu và kết thúc. Các phụ đề không được chọn vẫn giữ nguyên vị trí.

Để thay thế toàn bộ rãnh phụ đề, nhấp chuột phải vào tiêu đề rãnh và chọn **Chuyển thành rãnh video**. Chữ đã chuyển đổi sẽ xuất hiện trong video và không còn nằm trong các bản xuất phụ đề nữa. Hoàn tác sẽ khôi phục lại phụ đề gốc.

## Thanh công cụ và chế độ va chạm khi kéo

Thanh dọc ở mép ngoài cùng bên trái của dòng thời gian điều khiển chế độ hút dính,
công cụ con trỏ và hành vi khi clip đang kéo chồng lên clip có sẵn:

| Nhóm | Công cụ | Phím tắt | Hành vi |
| --- | --- | --- | --- |
| Hút dính | Nam châm | <kbd>N</kbd> | Hút các thao tác di chuyển, cắt gọn và cắt vào con trỏ phát, cạnh clip, chu kỳ lặp và [nhịp đã phát hiện](#beat-detection). |
| Con trỏ | Mũi tên | <kbd>V</kbd> | Chọn, kéo và cắt gọn clip (<kbd>Alt+X</kbd> chuyển đổi giữa Mũi tên và Cắt). |
| Con trỏ | Cắt | <kbd>C</kbd> | Nhấp vào clip để tách tại khung hình đó. |
| Chế độ kéo | Ghi đè / Chèn | <kbd>Alt+O</kbd> | Cắt gọn hoặc tách các clip bên dưới tại vị trí bạn thả clip. |
| Chế độ kéo | Chặn | <kbd>Alt+B</kbd> | Dừng clip đang kéo ngay sát các clip lân cận trên cùng rãnh. |
| Chế độ kéo | Rãnh mới | <kbd>Alt+N</kbd> | Đặt clip bị va chạm sang một rãnh mới thay vì ghi đè. |

## Chỉnh sửa, nhóm và chuỗi thu gọn

- Kéo cạnh trái hoặc phải của clip để cắt gọn, nhấn <kbd>S</kbd> để tách tất cả
  các rãnh tại con trỏ phát (<kbd>Ctrl+K</kbd> / <kbd>⌘K</kbd> chỉ tách các clip
  đang chọn), hoặc nhấn <kbd>Q</kbd> và <kbd>W</kbd> để cắt gọn dồn phần đầu hoặc cuối clip
  đến con trỏ phát.
- Chọn clip (hoặc nhấp vào khoảng trống trên rãnh) rồi nhấn <kbd>D</kbd> hoặc
  <kbd>Delete</kbd> để xóa; dùng <kbd>Shift+D</kbd> hoặc <kbd>Shift+Delete</kbd>
  để xóa dồn và khép khoảng trống. Trên máy tính, nhấp chuột phải vào clip âm thanh và
  chọn **Xóa khoảng lặng** để tự động cắt bỏ các đoạn im lặng.
- Nhấn <kbd>Ctrl+G</kbd> / <kbd>⌘G</kbd> để nhóm các clip sao cho chúng di chuyển cùng nhau
  (<kbd>Ctrl+Shift+G</kbd> / <kbd>⌘⇧G</kbd> để bỏ nhóm).
- Nhấp chuột phải vào các clip đã chọn và chọn **Thu gọn chuỗi** để lồng chúng trực tiếp trên
  dòng thời gian. Bên trong chuỗi thu gọn đang mở rộng, nhấp chuột phải để thêm rãnh ở trên
  hoặc dưới, đưa clip ra ngoài trở lại hoặc chọn **Hủy liên kết thư mục** để tách thành
  một bản sao độc lập.

## Phát hiện nhịp

Shrimply có thể phân tích các clip tiết tấu và âm nhạc để vẽ các đường ô nhịp và phách xuyên suốt
dòng thời gian, giúp dựng phim khớp nhịp.

![Lưới phát hiện nhịp hiển thị các đường ô nhịp xanh lá nét liền có chấm ở mỗi phách thứ tư và các đường phách xanh lá nét đứt](../img/editor-beat-grid.svg)


### Bật hút dính theo nhịp

Hút dính theo nhịp kết hợp phân tích trên từng clip với chế độ hút dính của dòng thời gian:

1. Chọn một clip âm thanh từ tệp và bật **Phát hiện nhịp** trong
   thẻ Hiệu ứng của trình kiểm tra (hoặc nhấp chuột phải vào clip âm thanh trên dòng thời gian rồi
   chọn **Bật phát hiện nhịp**).
2. Bật Nam châm (<kbd>N</kbd>) trên thanh công cụ.
3. Nhấp chuột phải vào tiêu đề bên trái thước thời gian để mở menu Dòng thời gian.
   Đảm bảo **Hiện nhịp** đang bật (mặc định).

### Đọc và xóa dấu nhịp

- Mỗi phách thứ 4 (một ô nhịp) vẽ một đường xanh lá nét liền qua các rãnh kèm một chấm xanh lá
  trên clip âm thanh; các phách xen giữa vẽ đường xanh lá nét đứt. Khi thu nhỏ dòng thời gian,
  đường phách sẽ ẩn trước rồi mới đến đường ô nhịp ở mức thu nhỏ rộng.
- Các dấu nhịp tự động đi theo [tốc độ phát](effects.md#built-in-clip-cards) của clip
  (bao gồm cả phát ngược) và chế độ lặp, đồng thời bám theo lưới khung hình
  của dự án.
- Các clip không có nhịp đều sẽ báo *Không phát hiện được nhịp đáng tin cậy*. Dấu nhịp
  hoạt động tự động và không thể kéo thủ công; hãy tắt **Phát hiện nhịp** trên
  clip để xóa chúng.

## Ghi âm và ghi hình trực tiếp

- Di chuyển đầu phát đến thời điểm bắt đầu và nhấp vào biểu tượng Ghi trên tiêu đề rãnh video hoặc rãnh âm thanh. Quá trình phát sẽ chạy trong khi ghi và tự động dừng trước clip tiếp theo trên rãnh đó.
- Nhấp chuột phải vào biểu tượng Ghi của một rãnh để chọn giữa các đầu vào micrô, **Ghi màn hình** (máy tính), hoặc đầu vào máy ảnh (web).
- Chọn **Thêm → Thêm clip… → Video trực tiếp** hoặc **Micrô trực tiếp** để đặt một khe ghi có thể tái sử dụng trên dòng thời gian và điều khiển việc ghi từ Trình kiểm tra.
- Trên Android, chọn một clip **Video trực tiếp** và chọn máy ảnh trong **Đầu vào trực tiếp**. Nhấn **Bật máy ảnh** cho dự án cục bộ hoặc **Chia sẻ máy ảnh với dự án** cho dự án chia sẻ. Cấp quyền truy cập máy ảnh và nhấn **Ghi clip**. Quá trình ghi chỉ bao gồm video. Rời khỏi trình chỉnh sửa sẽ dừng máy ảnh.

## Phím tắt và bộ thiết lập sẵn

Nhấn <kbd>Ctrl+?</kbd> / <kbd>⌘?</kbd> (hoặc chọn **Phím tắt** trong
menu dự án) để tìm kiếm và tùy chỉnh phím tắt trong cả chín phạm vi, hoặc
nhập và xuất tệp `shrimply-shortcuts.toml`. Bộ chọn thiết lập sẵn bao gồm
Shrimply (mặc định), Premiere Pro, DaVinci Resolve, Final Cut Pro, Kdenlive,
VEGAS Pro, CapCut, Windows và Bog.

| Phím tắt mặc định | Hành động |
| --- | --- |
| <kbd>Space</kbd>, <kbd>K</kbd>, <kbd>L</kbd> | Phát/Tạm dừng, Tạm dừng và Phát tiến (nhấn <kbd>L</kbd> lần nữa để tăng tốc) |
| <kbd>Left</kbd> / <kbd>Right</kbd> (<kbd>Shift</kbd> để nhảy ±5) | Tiến hoặc lùi 1 khung hình (hoặc 5 khung hình) |
| <kbd>Up</kbd> / <kbd>Down</kbd> | Nhảy tới điểm cắt trước hoặc sau |
| <kbd>S</kbd> / <kbd>Ctrl+K</kbd> (<kbd>⌘K</kbd>) | Tách tất cả rãnh / tách các clip đã chọn tại con trỏ phát |
| <kbd>Q</kbd> / <kbd>W</kbd> | Cắt gọn dồn đầu hoặc cuối clip tới con trỏ phát |
| <kbd>D</kbd> / <kbd>Shift+D</kbd> | Xóa vùng chọn hoặc khoảng trống / xóa dồn vùng chọn |
| <kbd>Ctrl+D</kbd> (<kbd>⌘D</kbd>) / <kbd>Ctrl+R</kbd> (<kbd>⌘R</kbd>) | Nhân đôi vùng chọn / đổi tốc độ clip |
| <kbd>Ctrl+Shift+V</kbd> (<kbd>⌘⇧V</kbd>) | Thay thế thuộc tính trên các clip đã chọn |
| <kbd>Z</kbd> / <kbd>F11</kbd> (<kbd>⌘⌃F</kbd>) | Bật/tắt thu phóng dòng thời gian / xem trước toàn màn hình |
