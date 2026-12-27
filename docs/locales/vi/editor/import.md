# Nhập dự án

Trên máy tính, chọn **Mở dự án**, chọn một tệp dự án hoặc dòng thời gian từ
trình dựng phim khác, rồi chọn nơi lưu dự án `.shrimp` đã chuyển đổi. Hãy xem
xét mọi cảnh báo chuyển đổi và đối chiếu dòng thời gian với bản dựng gốc trước
khi tiếp tục.

## Các định dạng dự án và dòng thời gian được hỗ trợ

| Trình dựng phim hoặc định dạng | Tệp được chấp nhận |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

Nếu hộp thoại chọn tệp của bạn mở gói `.fcpxmld` như một thư mục, hãy chọn
`Info.fcpxml` bên trong đó.

## Xử lý phương tiện khi nhập

Giữ các tệp phương tiện được tham chiếu tại đúng đường dẫn ghi trong dòng thời
gian nguồn (hoặc trong cùng các thư mục tương đối khi chuyển dự án giữa các máy
tính). Khi lưu, Shrimply sao chép các luồng của mỗi nguồn MKV hoặc WebM một lần vào thư mục dự án mà không mã hóa lại. Shrimply dùng MP4 khi có thể và MKV cho VP8 hoặc khi cần. Bạn có thể liên kết lại các tệp bị thiếu sau.

Để kết xuất dòng thời gian đã nhập từ dòng lệnh, trước tiên hãy mở và lưu nó
thành `.shrimp` trong trình dựng; xem [CLI](cli.md#render-a-project).
