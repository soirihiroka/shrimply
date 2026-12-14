# Kdenlive

Mở tệp `.kdenlive` sẽ chuyển đổi dòng thời gian đang hoạt động thành một dự án
Shrimply mới. Đây là quá trình chuyển đổi một chiều. Trình nhập sử dụng đường dẫn
phương tiện gốc và bỏ qua proxy. Xem [Nhập dự án](../import.md#media-handling-on-import) để biết cách xử lý MKV và WebM.

Chỉ các hàng **Hỗ trợ** và **Gần đúng** bên dưới được chuyển đổi; mọi thứ khác
đều bị bỏ qua.

## Dự án và dòng thời gian

| Tính năng Kdenlive | Trạng thái | Kết quả nhận được |
| --- | --- | --- |
| Tốc độ khung hình và kích thước khung hình | Hỗ trợ | Lấy từ hồ sơ (profile) dự án. |
| Tỷ lệ điểm ảnh, chế độ quét, siêu dữ liệu màu, tên hồ sơ và thiết lập âm thanh | Không nhập | Shrimply giữ nguyên giá trị mặc định của mình. |
| Tên dự án | Gần đúng | Tên tệp `.kdenlive`. Tiêu đề dự án của Kdenlive bị bỏ qua. |
| Thứ tự rãnh video và âm thanh | Hỗ trợ | Các rãnh đen và rãnh xem trước dòng thời gian bị loại bỏ. |
| Trạng thái bật/tắt rãnh | Hỗ trợ | Thiết lập ẩn của Kdenlive (âm thanh, video hoặc cả hai) trở thành trạng thái bật/tắt của rãnh. |
| Tên rãnh, khóa, chiều cao, thu gọn, nhắm mục tiêu và hiệu ứng rãnh | Không nhập | Bị loại bỏ. |
| Khoảng trống, vị trí clip, cắt tỉa vào/ra và thời lượng nguồn | Hỗ trợ | Vị trí, khoảng trống và cắt tỉa tuân theo tốc độ khung hình của dự án. |
| Cả hai làn của một rãnh Kdenlive | Gần đúng | Mỗi làn không trống trở thành một rãnh riêng. Phần hòa trộn giữa các làn bị loại bỏ. |
| Chuỗi lồng nhau | Gần đúng | Các chuỗi dùng trên dòng thời gian trở thành chuỗi thu gọn. Chuỗi trong thư viện không dùng tới và phụ đề trong chuỗi lồng nhau bị bỏ qua. |
| Hòa trộn, chuyển cảnh mờ dần, quét hình và tổ hợp | Không nhập | Bị loại bỏ. |
| Điểm đánh dấu dòng thời gian và điểm đánh dấu clip | Gần đúng | Trở thành ghi chú kèm văn bản. Độ dài khoảng được giữ nguyên. Điểm đánh dấu dạng điểm trở thành ghi chú dài một khung hình. Điểm đánh dấu clip đi theo phần cắt tỉa và tốc độ của bản sao đó, kể cả phát ngược. Điểm đánh dấu trong chuỗi lồng nhau hiện trên dòng thời gian đang hoạt động. Ghi chú chồng lấn được đặt lên các rãnh riêng. Clip có cả âm thanh lẫn video tạo ra một ghi chú. Màu danh mục dùng bảng màu của Shrimply. Ghi chú sẽ không di chuyển nếu bạn chỉnh sửa clip nguồn sau này. |
| Nhóm clip, vùng chọn, ghi chú, thư mục thư viện, ảnh thu nhỏ và clip chưa dùng | Không nhập | Bị loại bỏ. |
| Đường dẫn xem trước và trạng thái giao diện trình dựng | Không nhập | Bị loại bỏ. |

## Phương tiện và trình tạo

| Nguồn Kdenlive | Trạng thái | Kết quả nhận được |
| --- | --- | --- |
| Tệp video và âm thanh | Hỗ trợ | Được nhập cùng luồng video hoặc âm thanh đã chọn. Khả năng phát vẫn phụ thuộc vào mức hỗ trợ phương tiện của Shrimply. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG và PDF | Hỗ trợ | Được nhập dưới dạng ảnh. Tệp PDF sử dụng trang đầu tiên. |
| Ảnh nhiều lớp Krita và PSD | Hỗ trợ | Các lớp được nhập vào. Phép co giãn dùng phương pháp lân cận gần nhất (nearest-neighbor). |
| Tốc độ không đổi, phát ngược và giữ cao độ | Hỗ trợ | Tốc độ, phát ngược và khóa cao độ đều được chuyển sang, bao gồm cả phần cắt tỉa khi phát ngược. |
| Tốc độ biến đổi (ánh xạ lại thời gian) | Không nhập | Biến thiên tốc độ bị bỏ qua. |
| Kích thước nguồn, lựa chọn luồng và hướng xoay phương tiện | Hỗ trợ | Được nhập khi tệp có ghi nhận các thông tin này. |
| Proxy | Gần đúng | Sử dụng tệp gốc. Tệp proxy bị bỏ qua. |
| Màu đặc | Hỗ trợ | Được nhập thành nền màu đặc, bao gồm độ trong suốt. |
| Thanh màu chuẩn (Color bars) | Gần đúng | Được nhập thành Mẫu thử nghiệm (Test Pattern) tĩnh của Shrimply. Các kiểu thanh màu của Kdenlive không khớp nên kiểu đã chọn bị loại bỏ. |
| Nhiễu trắng | Gần đúng | Được nhập thành video và âm thanh nhiễu trắng của Shrimply. Mẫu nhiễu và hình ảnh stereo không được tái tạo giống hệt, và điểm bắt đầu sau khi cắt tỉa có thể bị lệch. |
| Bộ đếm, bao gồm tiếng bíp | Gần đúng | Chiều đếm, kiểu chữ, đếm kiểu drop-frame, cắt tỉa và nền xám trở thành văn bản động. Tiếng bíp trở thành các clip sóng sin 1 kHz dài một khung hình riêng biệt. Phông chữ có thể khác. Vòng tròn, tâm ngắm và kim quét của nền đồng hồ bị bỏ qua. |
| Các trình tạo và danh sách phát khác | Không nhập | Giữ nguyên đường dẫn phương tiện mà Shrimply có thể không phát được. |
| Clip tiêu đề và mẫu tiêu đề | Không nhập | Bị bỏ qua. |
| Chuỗi ảnh và trình chiếu ảnh | Không nhập | Thời gian trình chiếu bị bỏ qua. |
| Phần giữ chỗ cho phương tiện bị thiếu | Không nhập | Vẫn ở trạng thái thiếu. Shrimply giữ nguyên đường dẫn đã lưu. |

Các clip thanh màu, nhiễu trắng và bộ đếm thường được lưu trong các tệp `.mlt`
riêng đặt cạnh dự án. Những tệp đó phải đọc được trong quá trình nhập. Sau khi
chuyển đổi, mục trong Shrimply không còn cần tệp trình tạo nữa.

## Hiệu ứng video

Chỉ các hiệu ứng đang bật trên clip dòng thời gian mới được nhập. Hiệu ứng trên
clip trong thư viện, trên rãnh hoặc trên chuỗi đều bị bỏ qua.

| Hiệu ứng Kdenlive | Trạng thái | Kết quả nhận được |
| --- | --- | --- |
| Biến đổi (Transform) | Gần đúng | Vị trí, tỷ lệ, xoay, điểm neo, độ mờ đục và các khung hình chính của chúng đều được chuyển sang, kể cả co giãn không đồng đều. Các phép biến đổi xếp chồng được gộp lại. Độ nghiêng (shear) và phần cắt xén ở giữa ngăn xếp có thể bị lệch. |
| Chế độ hòa trộn Normal và Screen | Hỗ trợ | Các chế độ hòa trộn khác trở thành Normal. |
| Cắt xén (Crop) | Gần đúng | Cắt xén hình chữ nhật có hoạt ảnh được chuyển sang. Phần đệm bo góc, hình tròn hoặc có màu trở thành hình chữ nhật trơn. Phép cắt xén đặt sau phép xoay có thể áp dụng theo nguồn chưa xoay. |
| Làm mờ Gaussian | Gần đúng | Giữ nguyên tùy chọn chỉ làm mờ màu hoặc chỉ làm mờ alpha. Mọi lựa chọn kênh khác đều làm mờ toàn bộ ảnh. |
| Khóa sắc độ (Chroma key) | Gần đúng | Màu khóa và độ lệch (ánh xạ sang độ tương đồng của Shrimply, kể cả hoạt ảnh) được chuyển sang. Màu khóa có hoạt ảnh trở thành một màu cố định. Các thiết lập khóa khác dùng mặc định của Shrimply. |
| Độ bão hòa | Hỗ trợ | Được nhập thành bộ chỉnh màu, bao gồm hoạt ảnh. |
| Dịch chuyển sắc độ (Hue shift) | Hỗ trợ | Được nhập thành bộ chỉnh màu, bao gồm hoạt ảnh. |
| Lift / gamma / gain | Gần đúng | Kênh đỏ trở thành độ sáng, gamma và giá trị. Sự khác biệt giữa các kênh bị loại bỏ. |
| Hiện dần từ đen hoặc mờ dần về đen | Hỗ trợ | Được nhập thành hiệu ứng hiện dần hoặc mờ dần của clip. |
| Chỉnh màu chọn lọc | Không nhập | Bị loại bỏ. |
| Mọi hiệu ứng video khác | Không nhập | Bị loại bỏ. |

## Mặt nạ hiệu ứng

| Mặt nạ Kdenlive | Trạng thái | Kết quả nhận được |
| --- | --- | --- |
| Hình dạng Alpha hình chữ nhật và hình elip | Gần đúng | Bao gồm Crop, Làm mờ Gaussian, Chroma Key, Độ bão hòa, Hue Shift và Lift / Gamma / Gain. Mặt nạ được áp dụng cho từng bộ điều chỉnh trong nhóm. |
| Các hình dạng mặt nạ khác, chế độ khác, nhóm lồng nhau hoặc nhóm có hiệu ứng khác | Không nhập | Mặt nạ và các hiệu ứng trong nhóm bị bỏ qua. |

## Hiệu ứng âm thanh

| Tính năng âm thanh Kdenlive | Trạng thái | Kết quả nhận được |
| --- | --- | --- |
| Lớn dần và nhỏ dần clip | Hỗ trợ | Được nhập thành hiệu ứng fade âm thanh. |
| Độ lợi không đổi | Hỗ trợ | Được nhập thành bộ điều chỉnh Gain theo decibel. |
| Âm lượng có hoạt ảnh | Hỗ trợ | Các khung hình chính mức âm lượng trở thành bộ điều chỉnh Gain. |
| Mọi hiệu ứng âm thanh khác | Không nhập | Bị loại bỏ. |
| Hiệu ứng âm thanh rãnh và hòa âm | Không nhập | Bị bỏ qua. Chỉ hiệu ứng trên clip mới được nhập. |

## Phụ đề

| Tính năng phụ đề Kdenlive | Trạng thái | Kết quả nhận được |
| --- | --- | --- |
| Phụ đề trên chuỗi đang hoạt động (ASS) | Gần đúng | Thời gian, văn bản, ngắt dòng và khoảng trắng cứng đều được chuyển sang. |
| Phụ đề bị ẩn | Hỗ trợ | Rãnh phụ đề bị ẩn vẫn giữ trạng thái tắt. |
| Phông chữ, viền chữ, vị trí và kiểu dáng khác | Gần đúng | Được thay bằng một dòng phụ đề căn giữa ở phía dưới. |
| Phụ đề trong chuỗi lồng nhau và các định dạng phụ đề khác | Không nhập | Bị bỏ qua. |

## Khi quá trình nhập dừng lại

Trình nhập sẽ không ghi gì nếu cấu trúc dự án không hợp lệ, hoặc nếu một hiệu
ứng được hỗ trợ hay tệp đính kèm cần thiết bị lỗi định dạng. Điều này bao gồm
tệp dự án hỏng, thiếu tốc độ khung hình hoặc dòng thời gian, giá trị sai trong
hiệu ứng được hỗ trợ, và tệp PDF, ảnh nhiều lớp, tệp phụ đề hoặc tệp trình tạo
không đọc được.

Thiếu nguồn MKV và WebM sẽ làm dừng quá trình nhập. Các phương tiện bị thiếu
khác có thể giữ ở trạng thái ngoại tuyến khi nhập và sẽ hiển thị là bị thiếu khi
phát.
