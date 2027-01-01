# Phương tiện

## Thêm tệp và định dạng hỗ trợ

Kéo tệp vào [Dòng thời gian](timeline.md) hoặc Kho phương tiện, hoặc chọn một
rãnh rồi chọn **Thêm → Nhập phương tiện…** (hoặc **Nhập phụ đề…** trên rãnh phụ
đề). Tệp video và âm thanh được đặt trên rãnh video hoặc âm thanh; tệp WebVTT
được đặt trên rãnh phụ đề.

### Dán liên kết đa phương tiện

Trên máy tính, hãy dán liên kết video YouTube hoặc X (Twitter) hoặc liên kết tệp Pixabay trực tiếp lên dòng thời gian. **Dán văn bản** chèn văn bản gốc tại vị trí đầu phát. **Dán nội dung đa phương tiện** nhập một tệp tại vị trí đó và ghi lại liên kết công khai trong mục **URL nguồn** của Kho phương tiện. Các dự án chia sẻ sẽ tải tệp đã nhập lên thông qua đồng bộ hóa thông thường.

- **YouTube và X** sử dụng [tệp thực thi yt-dlp](https://github.com/yt-dlp/yt-dlp#installation) trong PATH của bạn. Để dùng một bản cài đặt cụ thể, hãy nhập đường dẫn tuyệt đối của nó vào **Cài đặt → Tích hợp → yt-dlp**. Flatpak sử dụng bản cài đặt của máy chủ. Cài đặt FFmpeg để gộp âm thanh và video. Để hỗ trợ đầy đủ YouTube, hãy cài đặt [yt-dlp-ejs và một môi trường chạy được hỗ trợ](https://github.com/yt-dlp/yt-dlp/wiki/EJS) như Deno hoặc Node.js. Các tệp thực thi yt-dlp chính thức đã bao gồm yt-dlp-ejs. Shrimply bỏ qua tệp cấu hình yt-dlp cá nhân và chỉ nhập một video đã ghi duy nhất.
- **Pixabay** hỗ trợ các tệp phương tiện trực tiếp trên `cdn.pixabay.com` và liên kết tải xuống dưới `pixabay.com/get/`. Không thể nhập trang mục Pixabay dưới dạng phương tiện.

Shrimply khởi chạy yt-dlp đã cài đặt cho mỗi lần dán phương tiện từ YouTube hoặc X. Nếu một trang web thay đổi, hãy [cập nhật yt-dlp](https://github.com/yt-dlp/yt-dlp#update) bằng trình quản lý gói bạn đã dùng để cài đặt, hoặc chạy `yt-dlp -U` đối với tệp nhị phân độc lập chính thức. Bạn vẫn có thể tiếp tục dùng phiên bản Shrimply hiện tại.

### Đóng gói lại (remux) MKV và WebM

Bạn có thể thêm trực tiếp tệp MKV và WebM vào dòng thời gian. Khi bạn [nhập dòng thời gian](interchange.md) từ trình chỉnh sửa khác, Shrimply sẽ sao chép các luồng sang tệp MP4 hoặc MKV tương thích. Tệp gốc được giữ nguyên. Nếu việc sao chép làm mất một rãnh, kênh alpha hoặc dữ liệu gói bổ sung, quá trình nhập sẽ dừng lại.

### Định dạng hỗ trợ

| Danh mục | Định dạng |
| --- | --- |
| Định dạng chứa video trên dòng thời gian | MP4, MOV, MKV, WebM |
| Codec video | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 và các codec được bộ giải mã phần cứng FFmpeg của backend GPU hỗ trợ |
| Camera RAW (tiện ích bổ sung trên máy tính) | RED R3D (`.r3d`) và Blackmagic RAW (`.braw`) thông qua [Codec không tự do](integrations/nonfree-codecs.md) |
| Hình ảnh và tài liệu | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG và PDF |
| Tác phẩm nhiều lớp | Photoshop (`.psd`) và Krita (`.kra`, tĩnh hoặc động) |
| Âm thanh | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus và WAV |
| Phụ đề | WebVTT (`.vtt`) |
| Nội dung 3D | OBJ, GLB, PLY và 3D Gaussian Splatting |
| Cảnh thủ tục và bên ngoài | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`) và [Manim](integrations/manim.md) (`.py`) |

Để chuyển đổi dự án từ các trình chỉnh sửa video khác, xem [Nhập](interchange.md).
Đối với các clip giọng nói, video và âm thanh được tạo sinh, xem
[AI cục bộ](integrations/local-ai.md) và [Google AI](integrations/google-ai.md).

## Krita và hình ảnh nhiều lớp

Các clip PSD và `.kra` hiển thị từng nút bật/tắt hiển thị cho từng lớp trong
Trình kiểm tra. Các tệp `.kra` động sử dụng tốc độ khung hình và phạm vi phát
được lưu trong Krita, bao gồm cả khung hình cuối cùng:

- Mở **Krita → Chế độ** trong Trình kiểm tra để chuyển giữa **Video** (phát các
  bản vẽ từng khung, khung hình chính độ mờ và mặt nạ Biến đổi tự do có hoạt
  ảnh) và **Một khung hình** (đóng băng khung hình và mặt nạ biến đổi đang hoạt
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

Nhập các tệp `.obj`, `.glb`, `.ply` hoặc 3D Gaussian Splatting vào rãnh video, hoặc tạo một cảnh trống bằng **Thêm → Thêm clip… → Cảnh 3D**. Trên các cảnh `.obj`, thêm đèn, mặt phẳng nền và các khối cơ bản 3D thông qua [bộ điều chỉnh Cảnh 3D](effects.md#modifier-catalog). Để khớp máy ảnh 3D với cảnh quay thực tế trên rãnh khác, xem [theo dõi máy ảnh 3D](integrations/local-ai.md#segmentation-tracking-and-ocr).

Chọn một clip Cảnh 3D và mở **Kiểu kết xuất → Trình kết xuất cảnh** để chọn cách Shrimply vẽ cảnh trong chế độ xem trước và xuất. **Dò tia** là mặc định. Chế độ này hỗ trợ mọi loại máy ảnh, ánh sáng môi trường, mặt phẳng nền, bóng đổ, phản chiếu và các bộ đổ bóng PBR, Toon và Depth.

Với máy ảnh phối cảnh hoặc trực giao, chọn **Tạo ảnh raster** cho lưới kiểm tra độ sâu, hình khối 3D và chữ 3D. Chế độ này dùng ánh sáng khuếch tán, màu đỉnh và kết cấu màu cơ bản. Đối với máy ảnh được theo dõi, phép chiếu phải giữ nguyên dạng phối cảnh trong suốt clip. Chuyển lại **Dò tia** để khôi phục cài đặt dò tia đã lưu.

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
