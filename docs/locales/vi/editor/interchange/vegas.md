# VEGAS Pro

Shrimply nhập dự án Sony và MAGIX VEGAS Pro (`.veg`) cùng với tệp phương tiện
nguồn của chúng. Nếu bạn chuyển dự án từ Windows, hãy giữ các tệp phương tiện
trong cùng các thư mục tương đối so với tệp `.veg`. Xem
[Trao đổi dòng thời gian](../interchange.md#media-handling) để biết cách xử lý
đường dẫn phương tiện và tệp MKV/WebM.

## Nhập

Chỉ các hàng **Hỗ trợ** và **Gần đúng** bên dưới được chuyển đổi; mọi thứ khác
đều bị bỏ qua. Dự án phải chứa ít nhất một sự kiện dựa trên tệp được hỗ trợ để
có thể chuyển đổi.

| Tính năng VEGAS Pro | Trạng thái | Kết quả nhận được |
| --- | --- | --- |
| Kích thước khung hình và tốc độ khung hình | Hỗ trợ | Lấy từ cài đặt dự án VEGAS; ranh giới sự kiện bám theo lưới khung hình của dự án. |
| Rãnh video và âm thanh | Hỗ trợ | Giữ nguyên thứ tự rãnh và trạng thái tắt tiếng của rãnh. |
| Các sự kiện chồng lấn trên một rãnh | Gần đúng | Được đặt sang các rãnh liền kề. |
| Sự kiện video, âm thanh và ảnh tĩnh dựa trên tệp | Hỗ trợ | Giữ nguyên vết cắt, cắt tỉa, bản quay (take) đang hoạt động và nhóm sự kiện; các kênh âm thanh vòm được nhóm dùng chung một clip âm thanh. |
| Tốc độ phát và clip phụ phát ngược | Gần đúng | Được chuyển đổi; hãy kiểm tra ranh giới các clip phụ đã đổi tốc độ hoặc đảo ngược so với dòng thời gian gốc. |
| Độ mờ đục sự kiện, mức khuếch đại (gain) và hiệu ứng mờ dần ở mép | Gần đúng | Được chuyển đổi; hãy đối chiếu mức âm lượng và đường cong mờ dần với bản phối gốc. |
| Điểm đánh dấu và vùng | Gần đúng | Trở thành bình luận trên dòng thời gian, giữ nguyên nội dung và phạm vi. |
| Tiêu đề, phương tiện tạo sẵn và dự án `.veg` lồng nhau | Không nhập | Bị bỏ qua; hãy kết xuất chúng thành tệp phương tiện trong VEGAS trước khi chuyển đổi. |
| Pan/crop, chuyển động rãnh, hiệu ứng, vòng lặp, đường bao và định tuyến bộ trộn | Không nhập | Bị bỏ qua; hãy kết xuất các sự kiện có nhiều hiệu ứng trong VEGAS trước khi chuyển đổi. |

## Xuất

Shrimply không xuất dự án `.veg` gốc. Để đưa dòng thời gian Shrimply sang
VEGAS Pro, hãy xuất [Final Cut Pro 7 XML](premiere.md) (`.xml`) hoặc
[CMX 3600 EDL](edl.md) (`.edl`), hoặc kết xuất phương tiện trung gian qua
[Xuất](../export.md).
