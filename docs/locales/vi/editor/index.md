# Chỉnh sửa

Tạo dự án, thiết lập kích thước khung vẽ và tốc độ khung hình, sau đó thêm phương tiện vào
dòng thời gian.

## Không gian làm việc

Khung **xem trước** hiển thị bản dựng. **Dòng thời gian** dùng để sắp xếp các clip. Chọn một clip
để thay đổi cài đặt của nó trong **trình kiểm tra**.

## Các rãnh

| Rãnh | Chứa |
| --- | --- |
| Video | Cảnh quay, hình ảnh, văn bản và hình ảnh được tạo sinh. Các rãnh phía trên vẽ đè lên các rãnh phía dưới. |
| Âm thanh | Âm thanh, bản ghi âm và giọng nói được tổng hợp. |
| Phụ đề | Phụ đề có mốc thời gian mà bạn có thể kết xuất vào hình hoặc [xuất riêng](#captions-and-plain-text). |
| Bình luận | Ghi chú trên dòng thời gian, không xuất hiện trong bản xem trước và bản xuất. |

## Chỉnh sửa trên dòng thời gian

- Kéo clip để di chuyển. Kéo cạnh của clip để cắt gọn (trim).
- Nhấn <kbd>S</kbd> để tách tại con trỏ phát hoặc <kbd>Q</kbd> để cắt gọn dồn (ripple-trim).
- Sử dụng **Nhóm** để di chuyển các clip liên quan cùng nhau hoặc **Thu gọn chuỗi** để lồng
  chúng trên dòng thời gian.

## Phương tiện và định dạng hỗ trợ

Di chuyển con trỏ phát đến thời điểm bắt đầu mong muốn, chọn rãnh đích và
nhấp <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Thêm"> **Thêm**
trong phần điều khiển của rãnh đó để chọn
<img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/document-open-symbolic.svg" alt="Nhập"> **Nhập phương tiện…**
hoặc **Nhập phụ đề…**, hoặc kéo thả tệp trực tiếp vào dòng thời gian. Nếu nhiều
rãnh cùng loại đang được chọn, tệp sẽ được đưa vào tất cả các rãnh đó.

Tệp video và âm thanh chỉ có thể được nhập vào rãnh video hoặc âm thanh. Tệp WebVTT
chỉ có thể được nhập vào rãnh phụ đề. Khi nhập MKV và WebM, ứng dụng sẽ hỏi
xác nhận trước khi đóng gói lại (remux) không suy hao sang MP4 ngay trong thư mục của tệp nguồn.
Tệp MP4 đã tồn tại sẽ không bao giờ bị ghi đè. Dòng thời gian sử dụng tệp MP4 mới và sau khi
nhập thành công, một hộp thoại sẽ đề nghị giữ lại hoặc xóa tệp gốc (mặc định là giữ lại;
hủy bỏ hoặc lỗi sẽ không bao giờ xóa tệp gốc).

### Định dạng hỗ trợ

| Loại | Định dạng |
| --- | --- |
| Định dạng chứa video trên dòng thời gian | MP4 và MOV |
| Đầu vào video cần đóng gói lại | MKV và WebM. Shrimply sao chép các luồng đã nén vào tệp MP4 rồi chèn tệp đó. Quá trình nhập sẽ thất bại với codec không tương thích, tệp đính kèm hoặc dữ liệu gói bổ sung như độ trong suốt VP9 WebM. |
| Codec video | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 và các codec khác được hỗ trợ bởi bộ giải mã phần cứng FFmpeg của backend GPU đang hoạt động |
| Camera RAW (tiện ích bổ sung tùy chọn) | Blackmagic RAW (`.braw`) và RED (`.r3d`) thông qua [Codec không tự do](integrations/nonfree-codecs.md) |
| Hình ảnh và tài liệu | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG và PDF |
| Âm thanh | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus và WAV |
| Phụ đề | WebVTT |
| Ảnh nhiều lớp | PSD và Krita |
| Nội dung 3D | OBJ, GLB và PLY |
| Cảnh bên ngoài và cảnh theo thủ tục | [Blender](integrations/blender.md), [Manim](integrations/manim.md) và [Ebi](#ebi-clips) |

Việc phát lại và giải mã video yêu cầu GPU được hỗ trợ. Xem
[yêu cầu nền tảng](install.md). Để chuyển đổi các dòng thời gian có sẵn từ trình chỉnh sửa
khác, xem [Nhập](import.md).

### Clip Ebi

Kéo tệp `.ebi` vào một rãnh video (phần mở rộng cũ `.sanim` cũng được
chấp nhận). Lưu tập lệnh, mô-đun đã nhập hoặc tệp dữ liệu sẽ tự động làm mới
clip. Hãy kéo dài clip nếu hoạt ảnh dài hơn. Các giá trị được phơi bày bằng
[`reflect(...)`](../ebi/variables.md#reflected-inputs) sẽ xuất hiện trong trình kiểm tra.

Trong CLI, sử dụng `shrimply ebi get --help` và
`shrimply ebi set --help` để xem hoặc thay đổi các tham số phản chiếu.

### Tạo và ghi phương tiện

- **Tạo phương tiện:** Dùng nút **Thêm** tại một vị trí trống trên rãnh. Mục mới sẽ dừng
  trước clip tiếp theo. Tổng hợp giọng nói và tạo video yêu cầu có
  [máy chủ tính toán](../compute-server/install.md).
- **Ghi màn hình:** Trên rãnh video, mở bộ chọn quay màn hình của hệ thống và
  dừng lại trước clip tiếp theo trên rãnh đó.
- **Micrô:** Trên rãnh âm thanh, ghi âm từ thiết bị đầu vào mặc định.

Tiến trình phát sẽ tiếp tục chạy trong khi ghi, và clip đã ghi sẽ bắt đầu tại
vị trí ban đầu của con trỏ phát.

## Bộ hiệu chỉnh, khung hình chính và chuyển cảnh

Các bộ hiệu chỉnh chạy theo thứ tự từ trên xuống dưới. Chọn một clip để xem các bộ hiệu chỉnh khả dụng
trong trình kiểm tra. Sử dụng **Dán bộ hiệu chỉnh** để tái sử dụng chuỗi hiệu chỉnh đã sao chép lên
clip khác.

- **Khung hình chính và hoạt ảnh:** Thêm khung hình chính tại con trỏ phát, sau đó dùng
  đồ thị khung hình chính để điều chỉnh thời gian và đường cong tốc độ (easing). Dùng
  [biểu thức thuộc tính](../ebi/expressions.md) cho hoạt ảnh theo thủ tục.
- **Phát lại:** Dùng **Tùy chọn → Phát lại → Tốc độ khung hình** để giới hạn tần suất cập nhật của
  clip hình ảnh và các thuộc tính có khung hình chính. Chọn **Nguyên bản** cho
  nhịp khung hình thông thường của nguồn. Giới hạn này áp dụng trong cả xem trước và xuất, còn
  đồ thị khung hình chính vẫn giữ nguyên thời gian trên dòng thời gian. Bảng Phát lại cũng cung cấp
  tùy chọn tốc độ và lặp lại khi được hỗ trợ.
- **Bộ hiệu chỉnh video:** Bộ hiệu chỉnh vector hoạt động trên đường nét (path), còn bộ hiệu chỉnh raster hoạt động
  trên điểm ảnh (pixel). Một bộ hiệu chỉnh chuyển đổi giữa hai dạng sẽ làm thay đổi danh sách các bộ hiệu chỉnh
  có thể nối tiếp sau nó.
- **Chuyển cảnh:** Kéo vào trong từ góc **trên cùng bên trái** hoặc **trên cùng bên phải** của
  clip video hoặc âm thanh để thêm hiệu ứng hiện dần (fade in) hoặc mờ dần (fade out), rồi kéo tay cầm bên trong
  để thay đổi độ dài. Để thêm chuyển cảnh giữa hai clip, nhấp vào **phía trên
  điểm cắt** nơi hai clip tiếp giáp trên cùng một rãnh (xóa các hiệu ứng mờ dần ở mép riêng lẻ
  trước), kéo một trong hai tay cầm bên ngoài để chỉnh độ dài, hoặc nhấp vào chuyển cảnh để chỉnh cài đặt trong
  trình kiểm tra.

## Xuất

<span id="export-types"></span>

### Video và hoạt ảnh

| Codec video | Định dạng tệp | Bộ mã hóa phần cứng | Độ trong suốt |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux và Windows), VA-API (AMD và Intel trên Linux), VideoToolbox (macOS), MediaCodec (Android) | Không |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux và Windows) | Không |
| VP8 | MKV, WebM, AVI | Chỉ CPU | MKV và WebM |
| VP9 | MP4, MKV, WebM, AVI | Chỉ CPU | MKV và WebM |
| ProRes | MOV, MKV, AVI | Chỉ CPU | Hồ sơ 4444 và 4444 XQ |
| PNG | MOV, MKV, AVI | Chỉ CPU | Có |
| QuickTime Animation | MOV | Chỉ CPU | Có |
| FFV1 | MP4, MOV, MKV, AVI | Chỉ CPU | Có |
| Animated PNG | APNG | Chỉ CPU | Có |
| GIF | GIF | Chỉ CPU | Nền có Alpha dưới 128 |

Khả năng hỗ trợ bộ mã hóa phụ thuộc vào bản dựng và thiết bị của bạn. H.264, H.265 và AV1
cũng có bộ mã hóa phần mềm. Android có thể sử dụng bộ mã hóa phần mềm MediaCodec cho
H.264 và H.265 khi thiết bị cung cấp.

### Âm thanh

| Codec âm thanh | Tệp âm thanh độc lập | Định dạng chứa video |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Không | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Không | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

### Phụ đề và văn bản thuần

| Định dạng hoặc tùy chọn | Đầu ra |
| --- | --- |
| **YTT** | Kiểu dáng YouTube, vị trí, chú thích ruby và các đoạn có mốc thời gian. |
| **ASS** | Kiểu dáng, vị trí, xoay chữ và hiển thị theo thời gian. Văn bản dọc được chuyển thành ngang. |
| **WebVTT** | Nhấn mạnh, chú thích ruby, thời gian trong dòng phụ đề, CSS được hỗ trợ và vị trí. Văn bản xoay được chuyển thành ngang. |
| **SRT** | Văn bản và nhấn mạnh. Chú thích ruby trở thành `base (annotation)`. |
| **TXT** | Văn bản phụ đề kèm ngắt dòng và dòng trống giữa các phụ đề. |
| **Các rãnh** | Hợp nhất các rãnh đang bật hoặc xuất mỗi rãnh thành một tệp dạng `name-track-N.extension`. Các phụ đề trống sẽ bị bỏ qua. |

<span id="command-line-rendering"></span>
Để kết xuất không giao diện từ dòng lệnh, xem [CLI](cli.md#render-a-project).
