# Trao đổi dòng thời gian

Shrimply nhập tệp dự án và dòng thời gian từ các trình dựng phim khác, đồng thời
xuất ngược lại các dòng thời gian có thể chỉnh sửa mà không cần giải mã hay mã
hóa lại phương tiện của bạn.

- **Nhập**: Trên máy tính, chọn **Mở dự án**, chọn một tệp dự án hoặc dòng
  thời gian từ trình dựng khác, rồi chọn nơi lưu dự án `.shrimplydb` đã chuyển
  đổi. Hãy xem xét mọi cảnh báo chuyển đổi và đối chiếu dòng thời gian với bản
  dựng gốc trước khi tiếp tục.
- **Xuất**: Nhấp **Xuất** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) và chọn định
  dạng dòng thời gian dưới mục **Xuất → Loại tệp** để tiếp tục chỉnh sửa trong
  ứng dụng khác. Đối với tệp video, âm thanh hoặc phụ đề đã kết xuất, xem
  [Xuất](export.md).

## Các trình dựng và định dạng được hỗ trợ

Mở trang của từng trình dựng hoặc định dạng để xem bảng nhập và xuất chi tiết,
quy tắc chuyển đổi chính xác và các lưu ý.

| Trình dựng hoặc định dạng | Nhập | Xuất |
| --- | --- | --- |
| [Adobe Premiere Pro](interchange/premiere.md) | `.prproj`, FCP7 XML (`.xml`) | FCP7 XML (`.xml`) |
| [Final Cut Pro](interchange/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), FCP7 XML (`.xml`) | `.fcpxml`, FCP7 XML (`.xml`) |
| [DaVinci Resolve](interchange/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` | `.otio`, `.fcpxml`, `.xml`, `.edl` |
| [Kdenlive](interchange/kdenlive.md) | `.kdenlive` | `.kdenlive`, `.otio` |
| [VEGAS Pro](interchange/vegas.md) | `.veg` | Không có |
| [OpenTimelineIO](interchange/otio.md) | `.otio` | `.otio` |
| [CMX 3600 EDL](interchange/edl.md) | Không có | `.edl` |

Nếu hộp thoại chọn tệp của bạn mở gói `.fcpxmld` như một thư mục, hãy chọn
`Info.fcpxml` bên trong đó.

## Ma trận tính năng nhập

| Tính năng | Premiere (`.prproj`) | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Resolve (`.drp` / `.drt`) | VEGAS (`.veg`) | Kdenlive (`.kdenlive`) | OTIO (`.otio`) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Rãnh, vết cắt, khoảng trống, cắt tỉa | Hỗ trợ | Hỗ trợ | Hỗ trợ | Hỗ trợ | Hỗ trợ | Hỗ trợ | Hỗ trợ |
| Bật/tắt rãnh và clip | Hỗ trợ | Hỗ trợ | Hỗ trợ | Gần đúng | Hỗ trợ | Hỗ trợ | Hỗ trợ |
| Luồng phương tiện thay thế | Không nhập | Hỗ trợ | Hỗ trợ | Hỗ trợ | Gần đúng | Hỗ trợ | Gần đúng |
| Tốc độ, phát ngược, đóng băng | Gần đúng | Gần đúng | Gần đúng | Không nhập | Gần đúng | Hỗ trợ | Gần đúng |
| Chuyển cảnh cắt & làm mờ | Gần đúng | Gần đúng | Gần đúng | Gần đúng | Gần đúng | Gần đúng | Gần đúng |
| Biến đổi & cắt khung (kèm khung hình chính) | Không nhập | Gần đúng | Gần đúng | Không nhập | Không nhập | Gần đúng | Không nhập |
| Độ mờ đục & chế độ hòa trộn | Không nhập | Hỗ trợ | Hỗ trợ | Không nhập | Gần đúng | Hỗ trợ | Gần đúng |
| Hiệu ứng hình ảnh & màu sắc | Không nhập | Gần đúng | Gần đúng | Không nhập | Không nhập | Gần đúng | Không nhập |
| Độ lợi âm thanh, pan & hiệu ứng | Không nhập | Gần đúng | Gần đúng | Không nhập | Gần đúng | Gần đúng | Gần đúng |
| Tiêu đề & trình tạo | Không nhập | Gần đúng | Gần đúng | Không nhập | Không nhập | Gần đúng | Gần đúng |
| Phụ đề | Không nhập | Không nhập | Gần đúng | Gần đúng | Không nhập | Gần đúng | Không nhập |
| Chuỗi lồng nhau / thu gọn | Không nhập | Gần đúng | Gần đúng | Gần đúng | Không nhập | Gần đúng | Gần đúng |
| Điểm đánh dấu & ghi chú | Không nhập | Gần đúng | Gần đúng | Không nhập | Gần đúng | Gần đúng | Gần đúng |

## Ma trận tính năng xuất

| Tính năng | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Kdenlive (`.kdenlive`) | OpenTimelineIO (`.otio`) | CMX 3600 EDL (`.edl`) |
| --- | --- | --- | --- | --- | --- |
| Rãnh, vết cắt, khoảng trống, cắt tỉa | Hỗ trợ | Hỗ trợ | Hỗ trợ | Hỗ trợ | Chỉ một rãnh video |
| Bật/tắt rãnh & clip | Hỗ trợ | Hỗ trợ | Hỗ trợ | Hỗ trợ | Chỉ các clip được bật |
| Luồng phương tiện thay thế | Hỗ trợ | Hỗ trợ | Hỗ trợ | Gần đúng | Không xuất |
| Tốc độ, phát ngược, đóng băng | Hỗ trợ | Hỗ trợ | Hỗ trợ | Hỗ trợ | Tốc độ phát xuôi (`M2`) |
| Biến thiên tốc độ thay đổi | Không xuất | Gần đúng | Không xuất | Không xuất | Không xuất |
| Chuyển cảnh cắt & làm mờ | Gần đúng | Gần đúng | Chỉ làm mờ ở mép | Gần đúng | Hòa tan (`D`) |
| Biến đổi & cắt khung (kèm khung hình chính) | Gần đúng | Gần đúng | Gần đúng | Không xuất | Không xuất |
| Độ mờ đục & chế độ hòa trộn | Hỗ trợ | Hỗ trợ | Hỗ trợ | Gần đúng | Không xuất |
| Hiệu ứng hình ảnh & màu sắc | Gần đúng | Gần đúng | Gần đúng | Không xuất | Không xuất |
| Độ lợi âm thanh, pan & hiệu ứng | Gần đúng | Gần đúng | Gần đúng | Gần đúng | Không xuất |
| Tiêu đề & trình tạo | Gần đúng | Gần đúng | Gần đúng | Gần đúng | Không xuất |
| Phụ đề | Không xuất | Gần đúng | Không xuất | Không xuất | Không xuất |
| Chuỗi lồng nhau / thu gọn | Gần đúng | Gần đúng | Gần đúng | Gần đúng | Không xuất |
| Điểm đánh dấu & ghi chú | Gần đúng | Gần đúng | Gần đúng | Gần đúng | Gần đúng (`* LOC:`) |
| Giới hạn tốc độ khung hình | Số nguyên hoặc NTSC | Mọi tỷ lệ hữu tỷ | Mọi tỷ lệ hữu tỷ | Mọi tỷ lệ hữu tỷ | 23.976, 24, 25, 29.97, 30 fps |

<span id="media-handling-on-import"></span>

## Xử lý phương tiện

- **Khi nhập**: Giữ các tệp phương tiện được tham chiếu tại đúng đường dẫn ghi
  trong dòng thời gian nguồn (hoặc trong cùng các thư mục tương đối khi chuyển
  dự án giữa các máy tính). Khi lưu dự án đã chuyển đổi, Shrimply sao chép các
  luồng từ mỗi tệp MKV hoặc WebM được tham chiếu mà không mã hóa lại chúng.
  Shrimply dùng MP4 khi có thể giữ nguyên mọi rãnh, và dùng MKV cho VP8 hoặc
  các luồng khác cần Matroska. Các clip dùng chung một nguồn sẽ dùng chung một
  bản sao đặt cạnh tệp `.shrimplydb` mới. Bạn có thể liên kết lại các phương
  tiện bị thiếu trong Shrimply.
- **Khi xuất**: Các dòng thời gian đã xuất liên kết trực tiếp tới các tệp
  phương tiện cục bộ gốc, vì vậy hãy gửi kèm các tệp nguồn cùng với dòng thời
  gian đã xuất và liên kết lại nếu bạn di chuyển chúng. Phương tiện được nhúng
  hoặc ràng buộc phải được liên kết lại với tệp cục bộ trước khi xuất dòng thời
  gian.

Để kết xuất dòng thời gian đã nhập từ dòng lệnh, trước tiên hãy mở và lưu nó
thành `.shrimplydb` trong trình dựng; xem [CLI](cli.md#render-a-project).
