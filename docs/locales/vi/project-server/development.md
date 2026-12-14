# Phát triển Máy chủ dự án

## Chạy từ mã nguồn

Xuất [thông tin đăng nhập máy chủ](install.md#run-with-docker) trong shell của bạn và chạy
lệnh sau từ thư mục gốc của kho mã nguồn.

```console
$ make dev-project-server
```

Máy chủ lắng nghe trên `127.0.0.1:27486` (tắt tính năng khám phá LAN trên loopback)
và lưu dữ liệu vào `target/project-server-dev.sqlite` cùng
`target/project-server-dev.sqlite.blobs/`. Hãy sử dụng một phân vùng lưu trữ mới cho
các dự án giao thức 6. Chạy `make project-server-check` để kiểm tra mã nguồn Rust của máy chủ.

## Dựng ảnh Docker

Dựng container từ thư mục gốc của kho mã nguồn. Máy chủ sử dụng không gian làm việc Cargo
và lockfile riêng bên trong `project-server/`.

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Truyền `SHRIMPLY_BUILD_GIT_HASH` sẽ điền thông tin cho `--build-info` và `GET /v1` để
tính năng bảo trì từ xa có thể xác minh bản dựng đã chuẩn bị. Sử dụng `shrimply-project:local` làm
tên ảnh trong [tệp Compose hoặc lệnh Docker](install.md#run-with-docker) của bạn.
