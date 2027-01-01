# Máy chủ tính toán

Chạy các mô hình giọng nói, OCR, phân đoạn video, theo dõi camera 3D và tạo
video của Shrimply trên máy Linux x86-64 cục bộ hoặc từ xa. Trong giao diện
trình chỉnh sửa, máy chủ tính toán hiển thị tại
**Cài đặt → Máy chủ → Máy chủ suy luận**.

## Chạy bằng Docker Compose

Trên Linux x86-64, cài đặt Docker kèm Compose. Tăng tốc GPU yêu cầu NVIDIA
Container Toolkit và
[Docker Compose 2.30.0 trở lên](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Lưu [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
vào một thư mục riêng:

```docker-compose
name: server

services:
  server:
    image: ghcr.io/soirihiroka/shrimply-compute:${SHRIMPLY_SERVER_TAG:-tumbleweed}
    gpus: all
    network_mode: host
    environment:
      SHRIMPLY_SERVER_PORT: ${SHRIMPLY_SERVER_PORT:-27487}
    volumes:
      - ./.docker/huggingface:/root/.cache/huggingface
      - ./.docker/pneuma/models:/app/models
    healthcheck:
      test: curl -fso /dev/null http://localhost:$${SHRIMPLY_SERVER_PORT}/
      interval: 10s
      timeout: 3s
      retries: 3
      start_period: 5m
```

Khởi động container:

```console
$ docker compose up -d
```

Các mô hình sẽ tự tải xuống trong lần sử dụng đầu tiên vào `.docker/huggingface`
cạnh `compose.yaml`. Đặt các trọng số chuyển đổi giọng nói cục bộ của Pneuma
(`.safetensors` hoặc `.pth`) vào `.docker/pneuma/models`.

### Ảnh GPU và CPU

- - CUDA 12.6 là image mặc định (`tumbleweed`, hoặc `dev` cho kênh Dev).
- CUDA 13.0 (dành cho GPU NVIDIA Turing trở lên với trình điều khiển tương thích):

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- Xóa `gpus: all` khỏi `compose.yaml`. Giọng nói, OCR, phân đoạn SAM 2 và theo
  dõi camera COLMAP chạy được trên CPU; tạo video và VGGT-SLAM yêu cầu CUDA.

## Kết nối Shrimply

1. Mở **Cài đặt → Máy chủ → Máy chủ suy luận** và thêm `http://127.0.0.1:27487`
   (hoặc URL của máy chủ từ xa).
2. Chọn thiết bị đang hoạt động (`cuda:0`, `cpu`, v.v.) trong mục **Tính toán**.

Compose dùng mạng máy chủ (host networking) và máy chủ không có xác thực tích
hợp, vì vậy hãy giới hạn cổng `27487` cho các máy khách đáng tin cậy hoặc đặt
phía sau proxy có xác thực.

## Tác vụ được hỗ trợ

Xem [AI cục bộ](../editor/integrations/local-ai.md) để biết cách dùng từng công
cụ trong trình chỉnh sửa, và
[Giấy phép](../licenses.md#compute-server-and-model-weights) để xem điều khoản
AGPLv3 và trọng số mô hình.

| Công cụ trong trình chỉnh sửa | Mô hình | Thiết bị |
| --- | --- | --- |
| Chép lời (phụ đề giọng nói thành văn bản) | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA hoặc CPU |
| Văn bản thành giọng nói và Tạo giọng nói | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA hoặc CPU |
| Bộ điều chỉnh âm thanh Đổi giọng nói | Pneuma (trọng số cục bộ `.safetensors` / `.pth`) | CUDA hoặc CPU |
| Chọn văn bản trong bản xem trước tạm dừng (OCR) | PP-OCRv6-small | CUDA hoặc CPU |
| Bộ điều chỉnh raster Segment Anything 2 | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA hoặc CPU |
| Theo dõi camera 3D trên clip 3D | COLMAP (CUDA hoặc CPU), VGGT-SLAM (chỉ CUDA) | CUDA hoặc CPU |
| Clip Tạo video | MiniMax H3, Wan 2.1 / 2.2 | Chỉ CUDA |
