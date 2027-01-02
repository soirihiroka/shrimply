# Bộ hiệu chỉnh

Bộ hiệu chỉnh (modifier) thay đổi diện mạo hoặc âm thanh của một clip. Chọn clip và mở **Hiệu ứng**
trong trình kiểm tra để thêm bộ hiệu chỉnh và điều chỉnh thông số của nó.

## Cách các bộ hiệu chỉnh kết hợp

Mỗi bộ hiệu chỉnh xử lý kết quả từ bộ hiệu chỉnh ngay phía trên nó. Để tạo phông nền
cho tiêu đề, hãy dùng **Chỉnh màu** nhằm làm nổi bật tông ấm của hoàng hôn,
**Cắt khung** để lấy khung mặt trời và **Làm mờ Gaussian** để làm dịu chi tiết phía sau
chữ.

![Cùng cảnh hoàng hôn qua từng bước, từ cảnh quay gốc đến màu ấm hơn, cắt khung vuông và làm mờ nhẹ.](../img/editor-modifier-stages.svg)

Các bộ điều chỉnh khả dụng phụ thuộc vào clip và các hiệu ứng đã áp dụng. **Vector hóa** biến hình ảnh thành đường dẫn cho hiệu ứng vector và [chuyển cảnh](transitions.md#visual-intros-and-outros). Bạn có thể thêm **Làm mờ Gaussian**, **Đảo ngược** và các hiệu ứng pixel khác trực tiếp lên chữ và hình khối. Nguồn gốc vẫn có thể chỉnh sửa được. Đặt các hiệu ứng đường dẫn như **Đường dẫn rung** trước hiệu ứng pixel đầu tiên. Di chuyển **Biến đổi** trước hoặc sau hiệu ứng làm mờ sẽ thay đổi việc bạn thu phóng hình vẽ sắc nét hay kết quả đã làm mờ.

Dùng **Mành hóa** khi bạn muốn chọn lưới lấy mẫu. Tính năng này cũng hoạt động trên hình ảnh và video. Đặt hai giá trị **Kích thước** độc lập. Ví dụ, trên khung vẽ 1920 × 1080, lưới 320 × 270 với nội suy tăng **Gần nhất** tạo cho mỗi mẫu một hình chữ nhật 6 × 4. Dùng **Điểm ảnh hóa** để điều khiển trực tiếp kích thước khối.

**Tỷ lệ khung hình pixel** hiển thị chiều rộng của một mẫu chia cho chiều cao của nó tại điểm này trong ngăn xếp. Thay đổi giá trị này sẽ chỉnh sửa tỷ lệ ngang của bộ điều chỉnh **Biến đổi** tiếp theo, tự động thêm một Biến đổi căn giữa nếu cần. Chỉnh sửa tỷ lệ đó hoặc lưới lấy mẫu sẽ cập nhật tỷ lệ khung hình này. Không có giá trị kéo giãn riêng nào được lưu. Đối với biến đổi có độ nghiêng, mặt nạ hoặc điều khiển bằng biểu thức, hãy chỉnh sửa trực tiếp bộ biến đổi.

Để dùng lại một hiệu ứng, chọn **Sao chép** trên thẻ của nó, sau đó chọn **Dán bộ điều chỉnh** trên clip đích. **Thay thế thuộc tính** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>) thay thế tất cả thuộc tính và bộ điều chỉnh trên clip đích.

**Tạo hoạt ảnh cho rối Inochi2D từ video**

1. Khởi động máy chủ tính toán. Tính năng ghi nhận khuôn mặt sử dụng PyTorch trên thiết bị đã chọn và ưu tiên GPU CUDA khi khả dụng. Đối với máy chủ phát triển cục bộ, chạy `make dev-compute-server`. Lần thiết lập đầu tiên sẽ tải xuống và xác minh trọng số. Image máy chủ đã bao gồm sẵn chúng để sử dụng ngoại tuyến.
2. Trong trình chỉnh sửa trên máy tính, chọn một video và thêm **Inochi2D** làm bộ điều chỉnh đầu tiên được bật. Chọn **Máy chủ ghi nhận** trước khi chọn mô hình. Mặc định chạy trên localhost. Máy chủ từ xa sẽ nhận các khung hình JPEG đã thay đổi kích thước của video, bao gồm cả phần nền. Chỉ sử dụng máy chủ bạn tin cậy.
3. Chọn tệp `.inp` hoặc `.inx` trong mục **Mô hình**. Con rối sẽ thay thế hình ảnh video. Tắt bộ điều chỉnh để xem lại video gốc.

Khuôn mặt rõ nét nhất trong mỗi khung hình sẽ điều khiển các tham số đầu, mắt, lông mày và miệng tương ứng. Các tên quy ước như `Head:: Yaw-Pitch`, `Eye:: Left:: Blink` và `Mouth:: Shape` hoạt động tự động. Dùng **Cường độ biểu cảm** để điều chỉnh chuyển động và đặt khung hình chính cho **Vật lý** để thả hoặc khởi động lại chuyển động phụ.

Con rối có bộ biến đổi riêng. Vị trí là độ lệch so với tâm khung vẽ. Thu phóng sẽ vẽ lại lưới ở độ phân giải đầu ra. Độ chi tiết mịn vẫn phụ thuộc vào kết cấu của mô hình.

Xem trước có thể hiển thị tư thế nghỉ hoặc khung hình đã giải gần nhất trong khi ghi nhận và mô phỏng đang chạy. Trình chỉnh sửa lưu đệm chuyển động khuôn mặt cục bộ để tái sử dụng cho các con rối khác. Thay đổi khung hình con rối không làm ảnh hưởng đến quá trình ghi nhận và mô phỏng. Quá trình xuất sẽ chờ tư thế được yêu cầu. Nếu lần ghi nhận đầu tiên thất bại, hãy kiểm tra máy chủ và mô hình, sau đó tắt và bật lại bộ điều chỉnh để thử lại.

Với [CLI](cli.md), truyền mô hình khi thêm bộ điều chỉnh. Thay thế dự án, ID clip và đường dẫn tệp bằng thông tin của bạn. Xóa `--dry-run` để áp dụng.

```sh
shrimply --project shot.shrimplydb clips add-modifier --item-id "$CLIP_ID" --modifier Inochi2D --index 0 --model /path/to/avatar.inx --dry-run
```

Để điều khiển trực tiếp từng tham số giàn khung và bộ điều khiển vật lý, xem [Inochi2D trong Ebi](../ebi/elements/media.md).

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

### Tự động giảm âm nền

Chọn đoạn âm thanh và đặt **Vai trò** trong **Phát lại** hoặc **Đầu ra** đối với bộ tạo âm và bàn phím. Chọn **Chính** cho lời dẫn và **Nền** cho nhạc. Khi phát hoặc xuất, âm nền giảm 12 dB khi có âm thanh chính. Âm lượng giữ ở mức thấp trong khoảng nghỉ ngắn và tăng dần về mức cũ trong khoảng lặng dài hơn.

Nhạc có tên nghệ sĩ kèm ảnh bìa hoặc cả tên album và số thứ tự bài hát được nhập làm nhạc nền. Bản ghi, tệp được gắn thẻ lời nói và tệp thiếu thông tin mặc định là âm thanh chính. Bạn có thể đổi vai trò bất cứ lúc nào.

## Bộ nhớ đệm kết xuất

Thay vì một menu proxy riêng biệt, hãy thêm bộ hiệu chỉnh Bộ nhớ đệm (Cache) tại đúng vị trí trong chồng hình ảnh
hoặc âm thanh mà bạn muốn kết xuất trước:

- Trên clip hình ảnh raster, thêm Cache, chọn thiết lập H.265 (Gọn nhẹ, Cân bằng,
  Cao hoặc Không suy hao), rồi nhấp **Kết xuất trước** (hoặc **Kết xuất lại** sau khi chỉnh sửa phía trên).
- Trên clip âm thanh, thêm Cache, chọn Opus (Gọn nhẹ, Cân bằng, Cao) hoặc FLAC
  Không suy hao, rồi nhấp **Kết xuất trước** / **Kết xuất lại**.

## Ba cách tạo mặt nạ

| Cách tiếp cận | Cách thiết lập | Công dụng thường gặp |
| --- | --- | --- |
| Mặt nạ tiêu đề thẻ | Nhấp vào biểu tượng Mặt nạ ở tiêu đề của Tổng hợp (trên đầu ra raster) hoặc bất kỳ thẻ bộ hiệu chỉnh raster nào khác ngoài Cache. | Giới hạn độ mờ đục hoặc một hiệu ứng đơn lẻ (như làm mờ hay chỉnh màu) trong Hình chữ nhật, Elip hoặc Đa giác vẽ trên khung vẽ với điều khiển làm mềm biên, bo tròn và đảo ngược. |
| Bộ hiệu chỉnh Mặt nạ giữa hai clip | Thêm bộ hiệu chỉnh raster Mặt nạ, sau đó kéo nút **Nguồn** của nó từ trình kiểm tra thả sang một clip hình ảnh khác trên dòng thời gian. | Dùng chữ động, hình khối, video hoặc cảnh Ebi trên rãnh khác làm mặt nạ alpha hoặc độ sáng trực tiếp. |
| Segment Anything 2 | Thêm Segment Anything 2 (hoặc Tô trong suốt), đặt điểm tiền cảnh/hậu cảnh hoặc khung chọn trên khung xem trước, rồi nhấp **Phân tích**. | Theo dõi và tách chủ thể chuyển động qua các khung hình video thông qua [Máy chủ suy luận](../servers/compute-server.md). |

## Danh mục bộ hiệu chỉnh

| Giai đoạn hoặc rãnh | Bộ điều chỉnh |
| --- | --- |
| Cảnh 3D (`.obj`) | Mặt phẳng nền, Đèn điểm, Mặt trời, Đối tượng 3D, Hình khối 3D, Chữ 3D |
| Vector | Biến đổi, Độ mờ đục, Lặp lại, Đường dẫn rung, Độ lệch đường dẫn (chỉ dành cho Vẽ), HSV, Mặt nạ chữ (chỉ dành cho Chữ) |
| Mành hóa: biến đổi & giới hạn | Biến đổi, Cắt cúp (theo phần trăm hoặc pixel), Ghim góc, Giới hạn kết cấu, Lấy mẫu, Méo ống kính, Rung máy ảnh |
| Mành hóa: màu sắc & tông màu | Chỉnh màu, Phân loại màu, Đường cong màu, Chuyển đổi không gian màu, LUT, Bộ trộn kênh, Hai tông màu, Đảo ngược màu, Giảm mức màu, Ngưỡng, Phối màu hạt (Dithering) |
| Mành hóa: làm mờ, phát sáng & làm sắc nét | Làm mờ Gaussian, Làm mờ có hướng, Làm mờ tỏa tròn, Làm mờ thu phóng, Làm mờ Bokeh, Hiệu ứng thu nhỏ (Tilt-shift), Làm sắc nét, Phát sáng, Làm tối góc |
| Mành hóa: ánh sáng | Lóa ống kính, Vệt sáng anamorphic, Tia sao, Quầng sáng phim (Halation), Tia sáng, Lọt sáng, Quét sáng |
| Mành hóa: thời gian & khử nhiễu | Tiếng vọng hình ảnh (Echo), Dịch chuyển thời gian, Khử nhiễu video |
| Mành hóa: tách nền, mặt nạ & bộ nhớ đệm | Độ mờ đục, Tách nền màu (Chroma key), Tách nền sáng (Luma key), Mặt nạ, Segment Anything 2, Tô màu trong suốt, Viền Alpha, Đổ bóng, Bộ nhớ đệm |
| Mành hóa: cách điệu & biến dạng | Kuwahara, Khảm, Chấm bi, Bán sắc (Halftone), CRT, Nhiễu hạt, Quang sai màu, Phát hiện cạnh, Dập nổi, Ăn mòn, Mắt cá, Xoáy, Phồng, Sóng, Gương, Kính vạn hoa, Bản đồ dịch chuyển, Dịch chuyển nhiễu loạn, Nhiễu trục trặc (Glitch) |
| Âm thanh | Bộ nhớ đệm, Khuếch đại (Gain), Cân bằng trái phải (Pan), Cao độ (Pitch), Khử nhiễu (RNNoise / DeepFilterNet), EQ 3 băng tần, Bộ lọc, Cổng nhiễu (Noise gate), Độ rộng Stereo, Rung âm (Tremolo), Bitcrusher, Hợp xướng (Chorus), Nén âm (Compressor), Giới hạn âm (Limiter), Vang (Reverb), Cận cảnh, Mic điện thoại, Vọng (Echo), Biến dạng (Distortion), [Đổi giọng nói](integrations/local-ai.md#speech-and-voice) |

Để tạo hiệu ứng thu phóng tốc độ có viền màu, hãy thêm **Làm mờ thu phóng** và tăng **Tách màu**. Di chuyển **Chính giữa** đến điểm cần giữ sắc nét. Để thêm phản xạ từ nguồn sáng, hãy đặt **Lóa ống kính** lên trên nó. **Vệt sáng anamorphic** và **Tia sáng hình sao** bắt lấy các vùng sáng trong clip. Tăng **Ngưỡng** để chỉ lọc ra các vùng sáng chói nhất.

Trong **Đường cong màu**, chọn một kênh và kéo các điểm theo chiều dọc. RGB và các kênh màu riêng lẻ có năm mức đầu vào cố định. Ba đường cong sắc độ có sáu điểm xung quanh vòng tròn màu. Mỗi kênh giữ nguyên các thay đổi của nó khi bạn chuyển sang kênh khác. Tạo hoạt ảnh cho từng điểm hoặc dùng **Hòa trộn** để làm mờ dần toàn bộ phần chỉnh sửa.

Để điều khiển **Bản đồ dịch chuyển** bằng một clip khác, hãy kéo **Nguồn** vào clip đó trên dòng thời gian. Màu đỏ điều khiển dịch chuyển ngang và màu xanh lục điều khiển dịch chuyển dọc. Vùng xám trung tính và vùng trong suốt giữ nguyên hình ảnh. **Pha** xoay hướng dịch chuyển. Xóa nguồn để quay lại bản đồ thủ tục.

Có ba bộ điều chỉnh sử dụng các khung hình trước đó từ cùng một clip, bao gồm cả các hiệu ứng nằm phía trên chúng trong ngăn xếp. Ở đầu clip, chúng chỉ sử dụng các khung hình hiện có.

- **Tiếng vang** hòa trộn các bản sao trước đó của clip. Đặt **Khoảng cách khung hình** cho cự ly giữa các bản sao và **Suy giảm** cho tốc độ mờ dần của vệt đuôi.
- **Dịch chuyển thời gian** quét qua các khung hình trước đó trên toàn hình ảnh. **Góc** điều khiển hướng quét và **Khung hình** giới hạn độ trễ.
- **Khử nhiễu video** căn chỉnh tối đa bốn khung hình trước đó và làm mịn các pixel lân cận trong mỗi khung hình. Giảm **Ngưỡng** để giữ lại nhiều chi tiết hơn. Đặt **Cường độ theo thời gian** về 0 để chỉ lọc theo không gian. Trình kết xuất trên máy tính sử dụng dòng quang học. Trình duyệt tìm kiếm chuyển động trong phạm vi một pixel.

Mỗi khung hình bổ sung đều cần bộ nhớ. Nếu một ngăn xếp vượt quá giới hạn của trình kết xuất, hãy giảm **Khung hình** hoặc **Bản sao**, hoặc kết xuất sẵn các hiệu ứng trước đó bằng **Bộ nhớ đệm**.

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

Chọn một clip Paint (tạo từ **Thêm → Thêm clip… → Vẽ**) sẽ bổ sung bộ công cụ vẽ
vectơ vào thanh bên trái của khung Xem trước:

| Công cụ | Phím tắt | Hành động |
| --- | --- | --- |
| Bút | <kbd>B</kbd> | Vẽ nét vectơ (<kbd>[</kbd> / <kbd>]</kbd> thay đổi cỡ cọ; bảng mẫu chọn chất liệu cọ). |
| Tô màu | <kbd>F</kbd> | Tô đầy vùng khép kín. |
| Tẩy | <kbd>E</kbd> | Xóa từng đoạn nét vẽ. |
| Chỉnh điểm | Giữ <kbd>Ctrl</kbd> | Chỉnh lại các điểm điều khiển trên nét vẽ có sẵn. |
| Biến đổi nét | <kbd>T</kbd> | Di chuyển, thu phóng hoặc xoay các nét đã chọn. |
| Lớp hành (Onion skin) | −1 / +1 | Phủ mờ các khung hình Paint lân cận để làm hoạt ảnh từng khung hình. |
