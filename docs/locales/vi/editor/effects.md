# Bộ hiệu chỉnh

Bộ hiệu chỉnh (modifier) thay đổi diện mạo hoặc âm thanh của một clip. Chọn clip và mở **Hiệu ứng**
trong trình kiểm tra để thêm bộ hiệu chỉnh và điều chỉnh thông số của nó.

## Cách các bộ hiệu chỉnh kết hợp

Mỗi bộ hiệu chỉnh xử lý kết quả từ bộ hiệu chỉnh ngay phía trên nó. Để tạo phông nền
cho tiêu đề, hãy dùng **Cân chỉnh màu** nhằm làm nổi bật tông ấm của hoàng hôn,
**Cắt khung** để lấy khung mặt trời và **Làm mờ Gaussian** để làm dịu chi tiết phía sau
chữ.

![Cùng cảnh hoàng hôn qua từng bước, từ cảnh quay gốc đến màu ấm hơn, cắt khung vuông và làm mờ nhẹ.](../img/editor-modifier-stages.svg)

Các bộ hiệu chỉnh khả dụng phụ thuộc vào loại clip và những hiệu ứng đã áp dụng.
**Vectơ hóa** chuyển hình ảnh thành các đường nét cho hiệu ứng vectơ và
[chuyển cảnh](transitions.md#visual-intros-and-outros). **Điểm ảnh hóa (Rasterize)** chuyển
nội dung như hình khối hay cảnh 3D thành điểm ảnh cho các hiệu ứng như làm mờ.

Để tái sử dụng hiệu ứng, chọn **Sao chép** trên thẻ của hiệu ứng đó, rồi chọn **Dán bộ hiệu chỉnh** lên
clip đích. **Thay thế thuộc tính** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>)
thay thế toàn bộ thuộc tính và bộ hiệu chỉnh trên clip đích.

## Các thẻ clip tích hợp sẵn

Phía trên chồng bộ hiệu chỉnh, các clip hình ảnh có các thẻ cố định:

- Phát lại điều khiển tốc độ (phân số chính xác; giá trị âm phát ngược),
  giới hạn tốc độ khung hình (Gốc hoặc mức tùy chỉnh áp dụng cho cả hình ảnh lẫn
  khung hình chính) và chế độ lặp (Lặp lại, Ping Pong, Giữ nguyên hoặc Trống).
- Ổn định cung cấp ổn định máy quay L1 và MeshFlow (bị vô hiệu hóa khi luồng
  video mặt nạ alpha đang bật).
- Tổng hợp (Compositing) điều khiển hiển thị, nâng mẫu, độ mờ đục, chế độ hòa trộn và
  mặt nạ alpha ở cấp độ thẻ.
- Biến đổi và Mờ chuyển động thiết lập vị trí, tỷ lệ, xoay, điểm neo cũng như góc màn trập,
  pha và số lượng mẫu.

Các clip âm thanh được nhập bắt đầu với một bộ hiệu chỉnh Tăng âm (Gain) ở 0 dB trừ khi
[dự án được nhập](interchange.md) chỉ định mức khác. Bạn có thể sắp xếp lại, tắt
hoặc xóa nó giống như mọi bộ hiệu chỉnh khác.

## Bộ nhớ đệm kết xuất

Thay vì một menu proxy riêng biệt, hãy thêm bộ hiệu chỉnh Bộ nhớ đệm (Cache) tại đúng vị trí trong chồng hình ảnh
hoặc âm thanh mà bạn muốn kết xuất trước:

- Trên clip hình ảnh raster, thêm Cache, chọn thiết lập H.265 (Gọn nhẹ, Cân bằng,
  Cao hoặc Không suy hao), rồi nhấp **Nướng (Bake)** (hoặc **Nướng lại** sau khi chỉnh sửa phía trên).
- Trên clip âm thanh, thêm Cache, chọn Opus (Gọn nhẹ, Cân bằng, Cao) hoặc FLAC
  Không suy hao, rồi nhấp **Nướng** / **Nướng lại**.

## Ba cách tạo mặt nạ

| Cách tiếp cận | Cách thiết lập | Công dụng thường gặp |
| --- | --- | --- |
| Mặt nạ tiêu đề thẻ | Nhấp vào biểu tượng Mặt nạ ở tiêu đề của Tổng hợp (trên đầu ra raster) hoặc bất kỳ thẻ bộ hiệu chỉnh raster nào khác ngoài Cache. | Giới hạn độ mờ đục hoặc một hiệu ứng đơn lẻ (như làm mờ hay chỉnh màu) trong Hình chữ nhật, Elip hoặc Đa giác vẽ trên khung vẽ với điều khiển làm mềm biên, bo tròn và đảo ngược. |
| Bộ hiệu chỉnh Mặt nạ giữa hai clip | Thêm bộ hiệu chỉnh raster Mặt nạ, sau đó kéo nút **Nguồn** của nó từ trình kiểm tra thả sang một clip hình ảnh khác trên dòng thời gian. | Dùng chữ động, hình khối, video hoặc cảnh Ebi trên rãnh khác làm mặt nạ alpha hoặc độ sáng trực tiếp. |
| Segment Anything 2 | Thêm Segment Anything 2 (hoặc Tô trong suốt), đặt điểm tiền cảnh/hậu cảnh hoặc khung chọn trên khung xem trước, rồi nhấp **Phân tích**. | Theo dõi và tách chủ thể chuyển động qua các khung hình video thông qua [Máy chủ suy luận](../servers/compute-server.md). |

## Danh mục bộ hiệu chỉnh

| Giai đoạn hoặc rãnh | Bộ hiệu chỉnh |
| --- | --- |
| Cảnh 3D (`.obj`) | Mặt đất, Đèn điểm, Mặt trời, Đối tượng 3D, Hình khối 3D, Chữ 3D |
| Vectơ | Biến đổi, Độ mờ đục, Lặp lại, Đường nét rung, Dịch chuyển đường nét (chỉ Paint), HSV, Mặt nạ chữ (chỉ Văn bản) |
| Raster: biến đổi & biên | Biến đổi, Cắt khung (phần trăm hoặc pixel), Ghim góc, Biên kết cấu, Lấy mẫu, Méo ống kính |
| Raster: màu sắc & tông màu | Cân chỉnh màu, Phân loại màu, Bộ trộn kênh, Hai tông màu, Đảo ngược, Phân mức màu, Ngưỡng, Khuếch tán hạt (Dithering) |
| Raster: làm mờ, phát sáng & làm nét | Làm mờ Gaussian, Làm mờ hướng, Làm mờ tỏa tròn, Làm mờ thu phóng, Làm nét, Phát sáng, Tối góc |
| Raster: tách nền, mặt nạ & đệm | Độ mờ đục, Khóa màu (Chroma key), Khóa độ sáng (Luma key), Mặt nạ, Segment Anything 2, Tô trong suốt, Viền alpha, Đổ bóng, Cache |
| Raster: tạo phong cách & bóp méo | Kuwahara, Khảm, Halftone, CRT, Nhiễu hạt, Quang sai màu, Phát hiện cạnh, Chạm nổi, Xói mòn, Mắt cá, Xoáy nước, Phồng lên, Sóng, Gương, Kính vạn hoa, Bản đồ dịch chuyển |
| Âm thanh | Cache, Tăng âm, Cân bằng trái phải (Pan), Cao độ, Khử nhiễu (RNNoise / DeepFilterNet), EQ 3 băng tần, Bộ lọc, Cổng nhiễu, Độ rộng stereo, Rung âm (Tremolo), Bitcrusher, Hợp xướng, Bộ nén, Bộ giới hạn, Vang (Reverb), Cận cảnh, Micro điện thoại, Tiếng vọng, Méo tiếng, [Đổi giọng nói](integrations/local-ai.md#speech-and-voice) |

## Khung hình chính, đường cong và biểu thức

Các thuộc tính có thể tạo hoạt ảnh trong trình kiểm tra có nút bật/tắt Khung hình chính và Biểu thức:

- Biểu đồ khung hình chính chỉnh sửa giá trị vô hướng ở chế độ RawValue, vận tốc không gian hoặc màu sắc
  ở chế độ Speed và các lựa chọn rời rạc ở chế độ Step, đi kèm 73 bộ đường cong làm mượt
  (mặc định là Manim Smooth) cùng thao tác sao chép/dán khung hình chính bằng <kbd>Ctrl+C</kbd> / <kbd>Ctrl+V</kbd>
  (<kbd>⌘C</kbd> / <kbd>⌘V</kbd>).
- Nút mã lệnh bên cạnh thuộc tính sẽ tính toán một [biểu thức Ebi](../ebi/expressions.md)
  từ `value` hiện tại của thuộc tính (như `value + sin(t * 4) * 20`) và
  có thể định tuyến tín hiệu giữa các clip trong mục Tín hiệu.

## Clip Paint và các công cụ

Chọn một clip Paint (tạo từ **Thêm → Thêm clip… → Paint**) sẽ bổ sung bộ công cụ vẽ
vectơ vào thanh bên trái của khung Xem trước:

| Công cụ | Phím tắt | Hành động |
| --- | --- | --- |
| Bút | <kbd>B</kbd> | Vẽ nét vectơ (<kbd>[</kbd> / <kbd>]</kbd> thay đổi cỡ cọ; bảng mẫu chọn chất liệu cọ). |
| Tô màu | <kbd>F</kbd> | Tô đầy vùng khép kín. |
| Tẩy | <kbd>E</kbd> | Xóa từng đoạn nét vẽ. |
| Chỉnh điểm | Giữ <kbd>Ctrl</kbd> | Chỉnh lại các điểm điều khiển trên nét vẽ có sẵn. |
| Biến đổi nét | <kbd>T</kbd> | Di chuyển, thu phóng hoặc xoay các nét đã chọn. |
| Lớp hành (Onion skin) | −1 / +1 | Phủ mờ các khung hình Paint lân cận để làm hoạt ảnh từng khung hình. |
