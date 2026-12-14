# Phát triển Máy chủ tính toán

Yêu cầu Python 3.14 và `uv`. Từ thư mục gốc của kho mã nguồn:

```console
$ make dev-compute-server
$ make compute-server-check
```

## Dựng ảnh Docker

```console
$ docker build -t shrimply-compute:local compute-server
```

Truyền thêm `--build-arg CUDA_VERSION=13.0` cho biến thể CUDA 13.0. Xem [Cách hoạt động](index.md) để biết về API HTTP/MessagePack.
