# Phát triển máy chủ

Chạy hoặc kiểm tra mã nguồn của một trong hai máy chủ từ thư mục gốc kho lưu
trữ thông qua `Makefile`, hoặc dựng ảnh container cục bộ bằng Docker.

## Máy chủ dự án

### Chạy từ mã nguồn

Xuất [thông tin đăng nhập máy chủ](project-server.md#run-with-docker-compose)
trong shell của bạn và chạy:

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server` gắn vào `127.0.0.1:27486` (tắt khám phá mạng LAN trên
loopback) và ghi dữ liệu vào `target/project-server-dev.sqlite` cùng
`target/project-server-dev.sqlite.blobs/`.

### Dựng ảnh Docker

Máy chủ dự án có workspace Cargo và tệp khóa riêng bên trong `project-server/`.
Dựng từ thư mục gốc kho lưu trữ:

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Truyền `SHRIMPLY_BUILD_GIT_HASH` sẽ điền `--build-info` và `GET /v1` để
[bảo trì từ xa](project-server.md#remote-restart-and-upgrade) có thể xác minh
các bản dựng đã chuẩn bị.

## Máy chủ tính toán

### Chạy từ mã nguồn

Yêu cầu Python 3.14 và `uv`. Từ thư mục gốc kho lưu trữ:

```console
$ make dev-compute-server
$ make compute-server-check
```

### Dựng ảnh Docker

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

Truyền `--build-arg CUDA_VERSION=13.0` cho biến thể CUDA 13.0.
