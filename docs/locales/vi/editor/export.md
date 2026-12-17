# Xuất

Nhấp **Xuất** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) trên thanh tiêu đề để kết xuất
dòng thời gian thành tệp video, hoạt ảnh, âm thanh hoặc phụ đề.

## Dòng thời gian có thể chỉnh sửa

Trên máy tính, chọn định dạng dòng thời gian trong **Xuất → Loại tệp**. Giữ tệp nguồn cùng dòng thời gian và liên kết lại nếu di chuyển tệp.

Xuất các điểm cắt và liên kết đến nội dung cục bộ. Bỏ qua hiệu ứng, tiêu đề, phụ đề và các chuỗi lồng nhau.

- **Final Cut Pro 7 XML** (`.xml`) — Adobe Premiere Pro, DaVinci Resolve
- **Final Cut Pro XML** (`.fcpxml`) — Final Cut Pro
- **OpenTimelineIO** (`.otio`) — DaVinci Resolve, Kdenlive
- **CMX 3600 EDL** (`.edl`) — Chỉ xuất các đoạn cắt hình. Chỉ bật một rãnh video. Âm thanh và hiệu ứng sẽ bị bỏ qua.

<span id="export-types"></span>

## Video và hoạt ảnh

Mọi codec video ngoại trừ GIF, Animated PNG, PNG, QuickTime Animation và FFV1
đều yêu cầu chiều rộng và chiều cao khung vẽ là số chẵn (chia hết cho 2).

| Codec video | Định dạng chứa | Bộ mã hóa phần cứng | Độ trong suốt |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux và Windows), VA-API (AMD và Intel trên Linux), VideoToolbox (macOS), MediaCodec (Android), WebCodecs (Web) | Không |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux và Windows), WebCodecs (Web) | Không |
| VP8 | MKV, WebM, AVI | CPU (cùng WebCodecs khi được hỗ trợ) | MKV và WebM (máy tính) |
| VP9 | MP4, MKV, WebM, AVI | CPU (cùng WebCodecs khi được hỗ trợ) | MKV và WebM (máy tính) |
| ProRes | MOV, MKV, AVI | Chỉ CPU | Hồ sơ 4444 và 4444 XQ |
| PNG | MOV, MKV, AVI | Chỉ CPU | Có |
| QuickTime Animation | MOV | Chỉ CPU | Có |
| FFV1 | MP4, MOV, MKV, AVI | Chỉ CPU | Có |
| Animated PNG | APNG | Chỉ CPU | Có |
| GIF | GIF | Chỉ CPU | Nền có Alpha dưới `128` |

H.264, H.265 và AV1 cũng bao gồm bộ mã hóa CPU dự phòng trên máy tính, và
Android có thể chuyển sang bộ mã hóa phần mềm MediaCodec khi thiết bị cung cấp.
Trong [trình chỉnh sửa Web](web.md), hộp thoại xuất sẽ xác thực độ phân giải và
tốc độ khung hình so với khả năng WebCodecs của trình duyệt trước khi mã hóa.

### Xuất một khung hình

Để chụp ảnh tĩnh PNG tại vị trí con trỏ phát hiện tại mà không mở hộp thoại
Xuất, nhấp chuột phải vào clip video hoặc rãnh video trên dòng thời gian rồi
chọn **Sao chép khung hình** hoặc **Lưu khung hình…**.

## Âm thanh

Để xuất trực tiếp các clip âm thanh đã chọn, nhấp chuột phải vào chúng trên dòng
thời gian và chọn **Xuất âm thanh…**, hoặc chọn định dạng chỉ có âm thanh trong
hộp thoại **Xuất** chính:

| Codec âm thanh | Tệp âm thanh độc lập | Định dạng chứa video |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Không | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Không | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

## Phụ đề và văn bản thuần

Các định dạng chứa video có thể nhúng trực tiếp luồng phụ đề (`MOV_TEXT` trong
MP4/MOV, `WebVTT` trong WebM, `SubRip` trong MKV), hoặc bạn có thể xuất các tệp
phụ đề độc lập:

| Định dạng hoặc tùy chọn | Đầu ra |
| --- | --- |
| YTT | Kiểu dáng YouTube, vị trí, chú thích ruby và các đoạn có mốc thời gian. |
| ASS | Kiểu dáng, vị trí, xoay chữ và hiển thị theo thời gian (văn bản dọc được chuyển thành ngang). |
| WebVTT | Nhấn mạnh, ruby, thời gian trong dòng phụ đề, CSS được hỗ trợ và vị trí (văn bản xoay được chuyển thành ngang). |
| SRT | Văn bản và nhấn mạnh (ruby trở thành `base (annotation)`). |
| TXT | Văn bản thuần kèm ngắt dòng và dòng trống giữa các dòng phụ đề. |
| Các rãnh | Hợp nhất các rãnh đang bật vào một tệp hoặc xuất `name-track-N.ext` cho mỗi rãnh (các dòng trống sẽ bị bỏ qua). |

<span id="command-line-rendering"></span>
Để kết xuất không giao diện từ dòng lệnh, xem [CLI](cli.md#render-a-project).
