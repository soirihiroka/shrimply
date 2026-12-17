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
tính). Lưu dự án đã chuyển đổi sẽ đóng gói lại (remux) không suy hao các nguồn
MKV và WebM được tham chiếu sang MP4 đặt cạnh tệp `.shrimp` mới, dùng chung một
tệp MP4 cho các clip cùng tham chiếu tới một nguồn. Hãy liên kết lại các tệp MKV
hoặc WebM bị thiếu trong trình dựng gốc trước khi chuyển đổi; các tệp ngoại
tuyến khác vẫn giữ nguyên đường dẫn đã lưu để bạn liên kết lại trong Shrimply.

Để kết xuất dòng thời gian đã nhập từ dòng lệnh, trước tiên hãy mở và lưu nó
thành `.shrimp` trong trình dựng; xem [CLI](cli.md#render-a-project).
