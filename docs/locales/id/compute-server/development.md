# Pengembangan Server Komputasi

Memerlukan Python 3.14 dan `uv`. Dari root repositori:

```console
$ make dev-compute-server
$ make compute-server-check
```

## Membangun citra Docker

```console
$ docker build -t shrimply-compute:local compute-server
```

Berikan `--build-arg CUDA_VERSION=13.0` untuk varian CUDA 13.0. Lihat [Cara Kerja](index.md) untuk API HTTP/MessagePack.
