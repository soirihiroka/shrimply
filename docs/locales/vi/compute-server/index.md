# Cách hoạt động

Máy chủ tính toán (`compute-server/src/main.py`) thực thi các tác vụ học máy và thị giác máy tính tách biệt khỏi tiến trình trình chỉnh sửa qua HTTP bằng dữ liệu MessagePack và các sự kiện truyền phát liên tục (`queued`, `progress`, `result`, `error`; giao thức 4.1).

## Các điểm cuối (Endpoint)

| Điểm cuối | Mục đích | Thiết bị |
| --- | --- | --- |
| `GET /` | Trạng thái máy chủ, phiên bản giao thức, khả năng hỗ trợ, thiết bị Torch và mức tải | — |
| `GET /tts/models`, `/pneuma/models`, `/video-generation/models` | Danh mục các mô hình khả dụng | — |
| `PUT /compute/device?device=<id>` | Chọn thiết bị đang hoạt động (`cpu`, `cuda:0`, …) | — |
| `PUT /compute/jobs/{job_id}/heartbeat`, `DELETE /compute/jobs/{job_id}` | Duy trì kết nối và hủy tác vụ (khớp bằng tiêu đề UUID `Shrimply-Job-ID`) | — |
| `POST /transcriptions` | Chuyển giọng nói thành văn bản (Parakeet, Qwen3 ASR, Whisper, Distil-Whisper); chỉ mục phân đoạn 16 kHz | CUDA hoặc CPU |
| `POST /speech` | Chuyển văn bản thành giọng nói (Qwen3 TTS, IndexTTS 2 / 2.5); trả về WAV | CUDA hoặc CPU |
| `POST /pneuma/conversions` | Chuyển đổi giọng nói (Pneuma, trọng số cục bộ `.safetensors`/`.pth`); trả về WAV | CUDA hoặc CPU |
| `POST /ocr` | Nhận diện văn bản xem trước (`PP-OCRv6-small`) từ một ảnh PNG | CUDA hoặc CPU |
| `POST /sam2/analyses` | Phân đoạn video (SAM 2.1) từ gói lưu trữ khung hình | CUDA hoặc CPU |
| `POST /3dtracking/analyses` | Theo dõi camera 3D (COLMAP, VGGT-SLAM) từ gói lưu trữ khung hình | COLMAP: CUDA/CPU; VGGT-SLAM: CUDA |
| `POST /video-generations` | Tạo video (MiniMax H3, Wan 2.1 / 2.2) | Chỉ CUDA |

## Định dạng phương tiện và giới hạn

Các điểm cuối âm thanh chấp nhận âm thanh đã mã hóa (`{kind: "encoded", data: <bytes>}`, được giải mã qua PyAV/FFmpeg) hoặc PCM float32 little-endian xen kẽ (`{kind: "pcm", data: <bytes>, sample_rate, channels}`). Hình ảnh sử dụng bộ giải mã raster của Pillow (áp dụng hướng EXIF về RGB; từ chối EPS, PDF, PSD và WMF).

- **Âm thanh:** giới hạn giải mã 512 MiB; giới hạn tải lên 512 MiB cho chuyển giọng nói thành văn bản; giới hạn tải lên 64 MiB cho TTS (mẫu tham chiếu tối đa 15 giây) và chuyển đổi giọng nói.
- **OCR:** ảnh PNG tối đa 64 MiB và 35.389.440 điểm ảnh.
- **Tạo video:** tối đa 256 MiB cho mỗi mục tham chiếu, tổng cộng 512 MiB cho toàn bộ phương tiện.
- **Gói lưu trữ khung hình:** dung lượng gói tối đa 8 GiB (SAM 2: khung hình 1024×1024, 16 MiB/khung hình; theo dõi 3D: 64 MiB/khung hình JPEG).

Xem [Giấy phép](licenses.md) để biết điều khoản AGPL và trọng số mô hình.
