# Cài đặt Máy chủ tính toán

Chạy các tác vụ suy luận của Shrimply—giọng nói, OCR, phân đoạn, theo dõi 3D và
tạo video—trên máy Linux cục bộ hoặc từ xa.

## Chạy bằng Docker Compose

Trên Linux x86-64, hãy cài đặt Docker kèm Compose. Quyền truy cập GPU yêu cầu NVIDIA
Container Toolkit và [Docker Compose 2.30.0 trở lên](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Lưu [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
vào một thư mục riêng:

```docker-compose
name: server

services:
  server:
    image: ghcr.io/soirihiroka/shrimply-compute:${SHRIMPLY_SERVER_TAG:-dev}
    gpus: all
    network_mode: host
    volumes:
      - ./.docker/huggingface:/root/.cache/huggingface
      - ./.docker/pneuma/models:/app/models
    healthcheck:
      test: curl -fso /dev/null http://localhost:8787/
      interval: 10s
      timeout: 3s
      retries: 3
      start_period: 5m
```

Khởi động máy chủ:

```console
$ docker compose up -d
```

Các mô hình sẽ được tải xuống trong lần sử dụng đầu tiên. Compose lưu bộ nhớ đệm Hugging Face trong
`.docker/huggingface` nằm cạnh `compose.yaml`. Các mô hình chuyển đổi giọng nói cục bộ
(`.safetensors` hoặc `.pth`) nằm trong `.docker/pneuma/models`.

### GPU và CPU

Compose mặc định sử dụng ảnh **CUDA 12.6**. Đối với **CUDA 13.0** trên
GPU NVIDIA kiến trúc Turing trở lên cùng trình điều khiển tương thích:

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

Để chỉ sử dụng CPU, hãy xóa dòng `gpus: all` khỏi `compose.yaml`. Tính năng tạo video
và theo dõi camera VGGT-SLAM yêu cầu CUDA; giọng nói, OCR, phân đoạn và
theo dõi COLMAP có thể chạy trên CPU.

## Kết nối Shrimply

Trong **Cài đặt → Máy chủ → Máy chủ suy luận**, thêm `http://127.0.0.1:8787`
hoặc URL của máy chủ từ xa, sau đó chọn một thiết bị trong mục **Tính toán**.

Compose sử dụng chế độ mạng host (`network_mode: host`). Hãy giới hạn quyền truy cập cho các máy khách đáng tin cậy vì
API tính toán không có cơ chế xác thực tích hợp sẵn.

Xem [Cách hoạt động](index.md) để biết vòng đời yêu cầu, khả năng hỗ trợ và
các giới hạn, cũng như [Giấy phép](licenses.md) để biết điều khoản AGPL và trọng số mô hình.
