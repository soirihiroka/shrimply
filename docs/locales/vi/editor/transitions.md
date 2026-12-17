# Chuyển cảnh

Hiệu ứng vào (intro) và ra (outro) tạo hoạt ảnh cho phần đầu hoặc cuối của một clip đơn lẻ (kể cả phía trên các rãnh
dưới hoặc nền trong suốt). Chuyển cảnh cắt nối hai clip tiếp giáp nhau trên cùng một
rãnh.

![Kéo một góc trên vào trong để tạo hiệu ứng vào hoặc ra. Nhấp vào đỉnh vết cắt để thêm chuyển cảnh giữa hai clip.](../img/editor-transitions.svg)

## Tay cầm và thao tác trên dòng thời gian

Di chuyển con trỏ dọc theo cạnh trên của clip. Dấu chữ thập sẽ hiện ra ở các
góc và tại điểm giao nhau của hai clip.

1. Kéo vào trong từ góc trên bên trái để tạo hiệu ứng vào, hoặc từ góc trên bên phải
   để tạo hiệu ứng ra. Kéo tay cầm để điều chỉnh thời lượng.
2. Để thêm chuyển cảnh cắt, nhấp vào phần đỉnh của vết cắt nơi hai clip chạm nhau.
   Hãy gỡ bỏ mọi hiệu ứng vào hoặc ra tại vết cắt đó trước. Ở vết cắt trống, kéo sang trái để tạo
   hiệu ứng ra hoặc sang phải để tạo hiệu ứng vào.
3. Kéo một trong hai tay cầm ngoài để thay đổi độ dài chuyển cảnh đều ở cả hai phía
   của vết cắt. Kéo cạnh trên nằm giữa hai tay cầm để di chuyển vị trí cắt.
4. Nhấp vào vùng tô bóng bên dưới các tay cầm để kiểm tra chuyển cảnh.
   Mở **Nguồn** trong trình kiểm tra để phát bản xem trước A/B riêng biệt (hiển thị thẻ A
   và B, phát lại nét vẽ, biến hình văn bản hoặc đồng hồ âm lượng A/B).
5. Để xóa chuyển cảnh, kéo tay cầm của nó trở lại cạnh clip hoặc vết cắt
   cho đến khi thời lượng về 0. Không nhấn <kbd>Delete</kbd>,
   <kbd>Backspace</kbd> hay <kbd>D</kbd> khi đang chọn chuyển cảnh, vì
   phím tắt xóa sẽ xóa chính clip đó.

## Chuyển cảnh chuyển động liên kết và tách rời

Sáu chuyển cảnh cắt hình ảnh (Quét nhanh, Phóng đột ngột, Xoay tròn, Đẩy nảy, Lật và
Glitch) là các bộ chuyển động có công tắc **Liên kết** trong trình kiểm tra:

- Khi bật Liên kết (mặc định), clip đi ra và clip đi vào dùng chung
  chuyển động và đường cong tương ứng.
- Tắt Liên kết để gán cho clip đi ra và clip đi vào các bộ chuyển động
  và đường cong khác nhau (ví dụ: xoay clip đi ra trong khi
  clip đi vào bật nảy xuất hiện).
- Khi tắt Liên kết, menu Đi ra và Đi vào chỉ liệt kê sáu bộ
  chuyển động này. Bật lại Liên kết để quay về các kiểu hòa trộn tiêu chuẩn như
  Mờ chéo hoặc Quét màn.

## Hiệu ứng vào và ra cho hình ảnh

Hiệu ứng vào và ra khả dụng trên mọi clip hình ảnh ngoại trừ mục 3D (`OBJ` và
Gaussian Splatting), phụ đề và ghi chú. Mỗi đầu clip giữ bộ
thiết lập riêng.

| Clip | Các loại khả dụng | Ghi chú |
| --- | --- | --- |
| Mọi clip hình ảnh | Mờ dần, Trượt, Trượt + Mờ dần, Quất nhanh, Rơi xuống, Nổi lên, Bật nảy (Pop), Thu phóng + Làm mờ, Bật TV / Tắt TV, Lật, Glitch, Quét màn, Mống mắt, Quét đồng hồ, Thu phóng, Xoay tròn, Làm mờ, Điểm ảnh hóa, Hòa tan, Gấp tam giác, Origami, Quét vệt sáng, Lưới | Bật nảy (Pop) và Rơi xuống thêm độ đàn hồi hoặc nảy; Quất nhanh thêm làm mờ theo hướng; Thu phóng + Làm mờ chọn điểm hội tụ; Lưới mở lộ bằng hình tròn, vuông, thoi hoặc lục giác (đặt Cường độ hướng về 0% để hoạt ảnh mọi ô cùng lúc). |
| Clip văn bản | Biến hình (Morph) | Tạo hoạt ảnh theo từng chữ cái hoặc từng từ. |
| Clip Paint | Vẽ nét | Phát lại các nét vẽ kèm tùy chọn chồng nét, tính thời gian theo độ dài và hiện vùng tô. |
| Clip vectơ (Văn bản, Hình khối, Paint, SVG, Hình ảnh vectơ hóa) | Viết / Xóa viết, Khởi tạo, Ghép diện, Hội tụ, Dòng đường viền, Khúc xạ dịu, Hợp nhất hình thái, Tô màu sống động, Khuếch tán ngược / Khuếch tán | Chọn thứ tự Tuần tự hoặc Đồng thời trên các đường nét. |

## Chuyển cảnh cắt và làm mờ âm thanh

| Danh mục | Các loại |
| --- | --- |
| Hình ảnh: tiêu chuẩn | Mờ chéo, Mờ qua màu, Quét màn, Biến hình (Morph), Mống mắt, Quét đồng hồ, Hòa tan, Trượt, Đẩy, Thu phóng |
| Hình ảnh: bộ chuyển động | Quét nhanh (hướng, mờ chuyển động), Phóng đột ngột (cường độ), Xoay tròn (góc xoay), Đẩy nảy (hướng), Lật (phối cảnh), Glitch (cường độ) |
| Âm thanh: vào và ra | Mờ dần với đường cong nội suy tùy chọn |
| Âm thanh: chuyển cảnh cắt | Công suất đều (Equal Power) hoặc Tuyến tính |
