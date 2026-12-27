# Kdenlive

Shrimply nhập và xuất tệp dự án Kdenlive (`.kdenlive`, MLT XML). Quá trình
nhập sử dụng đường dẫn phương tiện gốc và bỏ qua proxy; quá trình xuất ghi một
dự án `.kdenlive` độc lập tham chiếu tới các tệp phương tiện cục bộ của bạn.
Xem [Trao đổi dòng thời gian](../interchange.md#media-handling) để biết cách xử
lý đường dẫn phương tiện và tệp MKV/WebM.

Chỉ các hàng **Hỗ trợ** và **Gần đúng** được truyền qua lại; mọi thứ khác đều
bị bỏ qua.

## Dự án và dòng thời gian

| Tính năng Kdenlive | Nhập | Xuất | Ghi chú |
| --- | --- | --- | --- |
| Tốc độ khung hình và kích thước khung hình | Hỗ trợ | Hỗ trợ | Được đọc từ và ghi vào `<profile>` của MLT. |
| Tỷ lệ điểm ảnh, chế độ quét, siêu dữ liệu màu, tên hồ sơ và thiết lập âm thanh | Không nhập | Không xuất | Shrimply giữ nguyên mặc định của mình khi nhập và ghi siêu dữ liệu 709 quét lũy tiến điểm ảnh vuông khi xuất. |
| Tên dự án | Gần đúng | Hỗ trợ | Khi nhập dùng tên tệp `.kdenlive`; khi xuất ghi tên dự án Shrimply vào tractor chuỗi chính. |
| Thứ tự rãnh video và âm thanh | Hỗ trợ | Hỗ trợ | Các rãnh đen và rãnh xem trước dòng thời gian bị bỏ qua khi nhập; khi xuất tạo `black_track` tiêu chuẩn cùng các tractor rãnh âm thanh và video. |
| Trạng thái bật/tắt rãnh | Hỗ trợ | Hỗ trợ | Ánh xạ qua lại với thuộc tính `hide` của MLT (`audio`, `video`, hoặc `both`). |
| Độ lợi âm thanh rãnh | Gần đúng | Hỗ trợ | Các bộ lọc `volume` / `gain` rãnh không đổi ánh xạ trực tiếp qua lại với độ lợi rãnh âm thanh Shrimply. |
| Khoảng trống, vị trí clip, cắt tỉa vào/ra và thời lượng nguồn | Hỗ trợ | Hỗ trợ | Vị trí, khoảng trống `<blank>` và phần cắt tỉa `in`/`out` bao gồm đầu cuối của MLT tuân theo tốc độ khung hình của dự án. |
| Cả hai làn của một rãnh Kdenlive | Gần đúng | Không xuất | Khi nhập, mỗi làn không trống trở thành một rãnh riêng và phần hòa trộn giữa các làn bị loại bỏ. |
| Chuỗi lồng nhau | Gần đúng | Gần đúng | Các chuỗi lồng nhau được sử dụng trở thành chuỗi thu gọn khi nhập và các chuỗi `<tractor>` lồng nhau trong `main_bin` khi xuất. |
| Hòa trộn, chuyển cảnh mờ dần, quét hình và tổ hợp | Không nhập | Không xuất | Phần hòa trộn và tổ hợp cấp rãnh bị bỏ qua; hiệu ứng làm mờ mép clip được hỗ trợ (xem Hiệu ứng video/âm thanh bên dưới). |
| Đường dẫn hướng dòng thời gian và điểm đánh dấu clip | Gần đúng | Gần đúng | Đường dẫn hướng chuỗi và màu danh mục ánh xạ qua lại với ghi chú dòng thời gian; điểm đánh dấu clip gắn qua `kdenlive:markers`. Đường dẫn hướng dạng điểm dùng một khung hình khi nhập. |
| Nhóm clip, vùng chọn, ghi chú, thư mục thư viện, ảnh thu nhỏ và clip chưa dùng | Không nhập | Không xuất | Bị loại bỏ. |

## Phương tiện và trình tạo

| Nguồn Kdenlive | Nhập | Xuất | Ghi chú |
| --- | --- | --- | --- |
| Tệp video và âm thanh | Hỗ trợ | Hỗ trợ | Giữ nguyên luồng video/âm thanh đã chọn (`vstream`/`astream`) và trạng thái tắt clip. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG và PDF | Hỗ trợ | Hỗ trợ | Được nhập dưới dạng ảnh (trang đầu tiên với PDF); được xuất thành nguồn `avformat` cục bộ. |
| Ảnh nhiều lớp Krita và PSD | Hỗ trợ | Hỗ trợ | Các lớp được nhập với phép co giãn lân cận gần nhất (nearest-neighbor). |
| Tốc độ không đổi, phát ngược và giữ cao độ | Hỗ trợ | Hỗ trợ | Truyền qua `timewarp` của MLT (`warp_speed`, `warp_resource`, `warp_pitch`). Khung hình đóng băng được xuất bằng bộ lọc `freeze` của MLT. |
| Tốc độ biến đổi (ánh xạ lại thời gian) | Không nhập | Không xuất | Biến thiên tốc độ bị bỏ qua; hãy dùng `.fcpxml` cho biến thiên tốc độ. |
| Kích thước nguồn, lựa chọn luồng và hướng xoay phương tiện | Hỗ trợ | Hỗ trợ | Lựa chọn luồng được truyền theo cả hai chiều; hướng xoay EXIF/vùng chứa được đọc khi nhập. |
| Proxy | Gần đúng | Không xuất | Quá trình nhập luôn dùng đường dẫn tệp gốc và bỏ qua proxy. |
| Màu đặc | Hỗ trợ | Hỗ trợ | Truyền qua nguồn `color` của MLT bao gồm kênh alpha. |
| Thanh màu chuẩn (Color bars) | Gần đúng | Gần đúng | Ánh xạ qua lại giữa `frei0r.test_pat_B` và Mẫu thử nghiệm (Test Pattern) của Shrimply. |
| Nhiễu trắng | Gần đúng | Gần đúng | Ánh xạ qua lại giữa `noise` của MLT và trình tạo Nhiễu trắng của Shrimply. |
| Bộ đếm, bao gồm tiếng bíp | Gần đúng | Không xuất | Được nhập thành văn bản động kèm các clip sóng sin 1 kHz dài một khung hình. |
| Clip tiêu đề (`kdenlivetitle`) | Không nhập | Gần đúng | Quá trình xuất ghi clip văn bản Shrimply thành XML `kdenlivetitle` (`QGraphicsTextItem`) kèm phông chữ, kích thước, màu sắc, in đậm/nghiêng và căn lề. |
| Chuỗi ảnh, trình chiếu ảnh và phần giữ chỗ cho phương tiện bị thiếu | Không nhập | Không xuất | Đường dẫn phương tiện bị thiếu được giữ lại để liên kết lại khi nhập. |

Các clip thanh màu, nhiễu trắng và bộ đếm trong dự án Kdenlive thường được
lưu trong các tệp `.mlt` riêng đặt cạnh dự án; những tệp đó phải đọc được trong
quá trình nhập.

## Hiệu ứng video

Khi nhập, chỉ các hiệu ứng đang bật trên clip dòng thời gian mới được nhập (hiệu
ứng trên clip trong thư viện, trên rãnh hoặc trên chuỗi bị bỏ qua).

| Hiệu ứng Kdenlive | Nhập | Xuất | Ghi chú |
| --- | --- | --- | --- |
| Biến đổi (`qtblend`) | Gần đúng | Gần đúng | Vị trí, tỷ lệ, xoay, độ mờ đục và khung hình chính được truyền theo cả hai chiều (kể cả co giãn không đồng đều). Các phép biến đổi xếp chồng được gộp lại khi nhập. |
| Chế độ hòa trộn (`qtblend`) | Hỗ trợ | Hỗ trợ | Normal, Add, Multiply, Screen, Overlay, Darken, Lighten, Color Dodge, Color Burn, Hard Light, Soft Light, Difference và Exclusion được ánh xạ trực tiếp. Chế độ không nhận diện được trở thành Normal. |
| Cắt xén (`qtcrop`) | Gần đúng | Gần đúng | Cắt xén hình chữ nhật có hoạt ảnh được truyền theo cả hai chiều. Phần đệm bo góc, hình tròn hoặc có màu trở thành hình chữ nhật trơn khi nhập. |
| Làm mờ Gaussian, hộp và theo hướng | Gần đúng | Gần đúng | `avfilter.gblur` giữ nguyên các mặt phẳng RGB/Alpha/RGBA và khung hình chính; `avfilter.dblur` giữ nguyên bán kính và góc; làm mờ hộp được xấp xỉ bằng làm mờ Gaussian khi nhập. |
| Khóa sắc độ và khóa độ sáng | Gần đúng | Gần đúng | `chroma` (màu khóa, độ tương đồng) và `frei0r.lumakey` (ngưỡng, độ mềm, đảo ngược) được truyền kèm khung hình chính. |
| Lift / gamma / gain và cân bằng trắng | Hỗ trợ | Hỗ trợ | `lift_gamma_gain` theo từng kênh RGB và nhiệt độ Kelvin `frei0r.colgate` ánh xạ qua lại với Phân loại màu (Color Grading) của Shrimply kèm khung hình chính. |
| Độ bão hòa, dịch chuyển sắc độ, độ sáng, độ tương phản và `avfilter.eq` | Hỗ trợ | Hỗ trợ | Ánh xạ qua lại với Cân chỉnh màu (Color Correction) kèm khung hình chính (`avfilter.eq`, `frei0r.hueshift0r`, `brightness`). |
| LUT 3D (`avfilter.lut3d`) | Hỗ trợ | Hỗ trợ | Truyền trực tiếp đường dẫn tệp LUT. |
| Đảo ngược, gương / lật, điểm ảnh hóa, tối góc, làm nét, hai tông màu, phân mức màu, ngưỡng, phát sáng, chạm nổi, phát hiện cạnh, kính vạn hoa, méo ống kính, quang sai màu, glitch, nhiễu hạt / hạt phim, khuếch tán hạt (dithering) | Gần đúng | Gần đúng | Được ánh xạ qua lại với các hiệu ứng MLT/`frei0r`/`avfilter` tương ứng kèm tham số có hoạt ảnh nếu được hỗ trợ. |
| Hiện dần từ đen hoặc mờ dần về đen | Hỗ trợ | Hỗ trợ | Ánh xạ qua lại với hiệu ứng hiện dần và mờ dần của clip (`fade_from_black`, `fade_to_black`). |
| Chỉnh màu chọn lọc, làm mờ tỏa tròn/thu phóng, đổ bóng và các hiệu ứng video khác | Không nhập | Không xuất | Bị bỏ qua. |

## Mặt nạ hiệu ứng

| Mặt nạ Kdenlive | Nhập | Xuất | Ghi chú |
| --- | --- | --- | --- |
| Hình dạng Alpha hình chữ nhật và hình elip (`mask_start-frei0r.alphaspot`) | Gần đúng | Gần đúng | Truyền vị trí, kích thước, xoay, làm mềm biên, đảo ngược và khung hình chính cho mọi bộ hiệu chỉnh video raster được hỗ trợ liệt kê ở trên. |
| Các hình dạng mặt nạ khác, chế độ khác, nhóm lồng nhau hoặc nhóm có hiệu ứng không được hỗ trợ | Không nhập | Không xuất | Bị bỏ qua. |

## Hiệu ứng âm thanh

| Tính năng âm thanh Kdenlive | Nhập | Xuất | Ghi chú |
| --- | --- | --- | --- |
| Lớn dần và nhỏ dần clip | Hỗ trợ | Hỗ trợ | Ánh xạ qua lại với hiệu ứng fade âm thanh của clip (`fadein`, `fadeout`). |
| Độ lợi không đổi và âm lượng có hoạt ảnh | Hỗ trợ | Hỗ trợ | Ánh xạ qua lại với bộ điều chỉnh Gain theo decibel (`volume`) kèm khung hình chính. |
| Âm lượng / độ lợi rãnh | Gần đúng | Hỗ trợ | Độ lợi rãnh không đổi ánh xạ qua lại với `<filter mlt_service="volume">` của rãnh. |
| Cân bằng trái phải (Pan), bộ lọc thông thấp / thông cao, dịch cao độ, EQ 3 băng tần, bộ nén, bộ giới hạn, cổng nhiễu, tiếng vọng, hợp xướng, rung âm, chuẩn hóa độ lớn âm thanh | Gần đúng | Gần đúng | Ánh xạ qua lại với `panner`, `avfilter.lowpass`, `avfilter.highpass`, `rbpitch`, `ladspa.1197`, `avfilter.acompressor`, `avfilter.alimiter`, `avfilter.agate`, `avfilter.aecho`, `avfilter.chorus`, `avfilter.tremolo` và `loudness` kèm khung hình chính. |
| Vang (Reverb), méo tiếng và mọi hiệu ứng âm thanh khác | Không nhập | Không xuất | Bị bỏ qua. |

## Phụ đề

| Tính năng phụ đề Kdenlive | Nhập | Xuất | Ghi chú |
| --- | --- | --- | --- |
| Phụ đề trên chuỗi đang hoạt động (ASS) | Gần đúng | Không xuất | Khi nhập, thời gian, văn bản, ngắt dòng và khoảng trắng cứng được truyền qua với kiểu mặc định căn giữa ở phía dưới; các rãnh bị ẩn vẫn giữ trạng thái tắt. Để xuất, hãy lưu phụ đề ASS độc lập qua [Xuất](../export.md#captions-and-plain-text). |
| Phụ đề trong chuỗi lồng nhau và các định dạng phụ đề khác | Không nhập | Không xuất | Bị bỏ qua. |

## Khi quá trình nhập dừng lại

Trình nhập sẽ không ghi gì nếu cấu trúc dự án không hợp lệ, hoặc nếu một hiệu
ứng được hỗ trợ hay tệp đính kèm cần thiết bị lỗi định dạng. Điều này bao gồm
tệp dự án hỏng, thiếu tốc độ khung hình hoặc dòng thời gian, giá trị sai trong
hiệu ứng được hỗ trợ, và tệp PDF, ảnh nhiều lớp, tệp phụ đề hoặc tệp trình tạo
không đọc được.
