# Phương tiện

## Thêm tệp và định dạng hỗ trợ

Kéo tệp vào [Dòng thời gian](timeline.md) hoặc Kho phương tiện, hoặc chọn một
rãnh rồi chọn **Thêm → Nhập phương tiện…** (hoặc **Nhập phụ đề…** trên rãnh phụ
đề). Tệp video và âm thanh được đặt trên rãnh video hoặc âm thanh; tệp WebVTT
được đặt trên rãnh phụ đề.

### Dán liên kết đa phương tiện

Trên máy tính, dán liên kết vào dòng thời gian rồi chọn **Dán văn bản** hoặc **Dán nội dung đa phương tiện**. Tệp đã nhập giữ lại URL nguồn. YouTube và X dùng [yt-dlp](https://github.com/yt-dlp/yt-dlp#update) đã cài trên máy. Hãy cập nhật bằng trình quản lý gói. Với trang Pixabay, hãy chọn tệp tải xuống trong trình duyệt.

### Đóng gói lại (remux) MKV và WebM

Khi mở tệp `.mkv` hoặc `.webm`, ứng dụng sẽ hỏi xác nhận trước khi sao chép
không mất dữ liệu các luồng của tệp sang một tệp `.mp4` mới trong cùng thư mục
(các tệp `.mp4` hiện có không bao giờ bị ghi đè). Sau khi chèn, hộp thoại sẽ hỏi
bạn muốn giữ hay xóa tệp gốc; giữ lại là mặc định, và việc hủy hoặc lỗi không
bao giờ xóa tệp gốc. Các tệp có codec không tương thích, tệp đính kèm hoặc gói
alpha VP9 không thể đóng gói lại.

### Định dạng hỗ trợ

| Danh mục | Định dạng |
| --- | --- |
| Định dạng chứa video trên dòng thời gian | MP4 và MOV |
| Video đầu vào được đóng gói lại | MKV và WebM (sao chép không mất dữ liệu sang MP4 khi nhập) |
| Codec video | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 và các codec được bộ giải mã phần cứng FFmpeg của backend GPU hỗ trợ |
| Camera RAW (tiện ích bổ sung trên máy tính) | RED R3D (`.r3d`) và Blackmagic RAW (`.braw`) thông qua [Codec không tự do](integrations/nonfree-codecs.md) |
| Hình ảnh và tài liệu | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG và PDF |
| Tác phẩm nhiều lớp | Photoshop (`.psd`) và Krita (`.kra`, tĩnh hoặc động) |
| Âm thanh | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus và WAV |
| Phụ đề | WebVTT (`.vtt`) |
| Nội dung 3D | OBJ, GLB, PLY và 3D Gaussian Splatting |
| Cảnh thủ tục và bên ngoài | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`) và [Manim](integrations/manim.md) (`.py`) |

Để chuyển đổi dự án từ các trình chỉnh sửa video khác, xem [Nhập](import.md).
Đối với các clip giọng nói, video và âm thanh được tạo sinh, xem
[AI cục bộ](integrations/local-ai.md) và [Google AI](integrations/google-ai.md).

## Krita và hình ảnh nhiều lớp

Các clip PSD và `.kra` hiển thị từng nút bật/tắt hiển thị cho từng lớp trong
Trình kiểm tra. Các tệp `.kra` động sử dụng tốc độ khung hình và phạm vi phát
được lưu trong Krita, bao gồm cả khung hình cuối cùng:

- Mở **Krita → Chế độ** trong Trình kiểm tra để chuyển giữa **Video** (phát các
  bản vẽ từng khung, khung hình chính độ mờ và mặt nạ Biến đổi tự do có hoạt
  ảnh) và **Khung hình đơn** (đóng băng khung hình và mặt nạ biến đổi đang hoạt
  động khi tệp được lưu, giữ nguyên độ dài clip và nút bật/tắt lớp).
- Các liên kết âm thanh của Krita bị bỏ qua (hãy nhập riêng tệp nhạc nền vào một
  rãnh âm thanh). Các mặt nạ uốn (warp), lồng (cage), làm lỏng (liquify) và lưới
  (mesh) không được hỗ trợ.

## Clip Ebi

Kéo tệp `.ebi` vào một rãnh video, hoặc tạo tập lệnh nhúng từ **Kho phương tiện
→ + → Tệp Ebi mới** (các tệp `.sanim` cũ cũng hoạt động). Khi lưu tập lệnh, mô-đun
được nhập hoặc tệp dữ liệu, clip sẽ tự động tải lại:

- Các giá trị khai báo bằng [`reflect(...)`](../ebi/variables.md#reflected-inputs)
  xuất hiện dưới dạng điều khiển trong Trình kiểm tra ở tab Hiệu ứng, còn các giá
  trị `export` / `sig` kết nối giữa các clip trong mục Signals (hoặc qua
  `shrimply ebi get` và `shrimply ebi set`).
- Chuyển sang **Nguồn** trong Trình kiểm tra để chỉnh sửa tập lệnh (và bật **Xem
  trước** để phát cảnh độc lập), hoặc mở
  [Biểu đồ đo](index.md#scopes-and-audio-monitor) để kiểm tra Cây phần tử Ebi
  trực tiếp và chọn phần tử trên khung vẽ.
- Các mốc có tên [`wait_until("cue", at=...)`](../ebi/animation.md#sync-with-narration)
  xuất hiện dọc theo cạnh dưới của clip. Kéo dấu mốc theo chiều ngang trên dòng
  thời gian (hoặc sửa dấu thời gian trong Trình kiểm tra) để căn chỉnh lại điểm
  dừng theo lời thuyết minh mà không làm dịch chuyển các mốc sau đó.

## Nội dung 3D

Nhập tệp `.obj`, `.glb`, `.ply` hoặc 3D Gaussian Splatting vào rãnh video, hoặc
tạo cảnh trống bằng **Thêm → Thêm clip… → Cảnh 3D**. Trên các cảnh `.obj`, thêm
đèn, mặt phẳng nền và hình khối 3D cơ bản thông qua
[bộ hiệu chỉnh Cảnh 3D](effects.md#modifier-catalog). Để khớp camera 3D với cảnh
quay thực tế ở rãnh khác, xem
[theo dõi camera 3D](integrations/local-ai.md#segmentation-tracking-and-ocr).

## Phụ đề

Thêm một rãnh phụ đề và kéo tệp `.vtt` vào (**Thêm → Nhập phụ đề…**), tạo dòng
phụ đề thủ công hoặc chép lời từ rãnh âm thanh bằng
[chuyển giọng nói thành văn bản của AI cục bộ](integrations/local-ai.md#speech-and-voice):

- Chọn clip phụ đề để chỉnh sửa văn bản và hướng chữ (Ngang, Dọc RTL, Dọc LTR,
  Xoay LTR, Xoay RTL) trong **Văn bản**.
- Bật ghi đè Bố cục và Giao diện cho từng clip (phông chữ, tỷ lệ, màu chữ/nền và
  kiểu viền) trong **Hiệu ứng**.
- Đặt cỡ chữ và nền phụ đề cho toàn dự án trong **Cài đặt → Giao diện**, thẻ
  ngôn ngữ rãnh trong **Rãnh**, và các tùy chọn xuất phụ đề trong
  [Xuất](export.md#captions-and-plain-text).
