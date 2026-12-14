# Nhập dự án

Trên máy tính, chọn **Mở dự án** và chọn một tệp dự án hoặc dòng thời gian, sau đó
chọn nơi lưu dự án `.shrimp` đã chuyển đổi. Hãy kiểm tra các cảnh báo nhập
và đối chiếu bản dựng đã chuyển đổi với bản gốc trước khi tiếp tục.

## Các định dạng dự án được hỗ trợ

| Trình dựng phim hoặc định dạng | Tệp |
| --- | --- |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |

Nếu hộp thoại chọn tệp hiển thị gói `.fcpxmld` dưới dạng thư mục, hãy mở
`Info.fcpxml` bên trong thư mục đó.

## Xử lý phương tiện khi nhập

Hãy giữ nguyên các tệp phương tiện được tham chiếu tại đúng đường dẫn trong dòng
thời gian nguồn. Khi lưu dự án đã nhập, Shrimply sẽ đóng gói lại (remux) phương tiện
MKV và WebM thành MP4 đặt cạnh tệp `.shrimp` mới. Các clip dùng chung nguồn sẽ
dùng chung một tệp MP4. Hãy liên kết lại các tệp MKV hoặc WebM bị thiếu trước khi
nhập. Các tệp bị thiếu khác vẫn được giữ liên kết để bạn liên kết lại trong Shrimply.

Để kết xuất dòng thời gian đã nhập từ dòng lệnh, trước tiên hãy mở và lưu nó thành
`.shrimp` trong trình dựng. Xem [CLI](cli.md#render-a-project).
