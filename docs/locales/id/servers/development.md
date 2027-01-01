# Pengembangan Server

Jalankan atau periksa salah satu server dari root repositori melalui `Makefile`,
atau bangun image kontainer lokal dengan Docker.

## Server Proyek

### Jalankan dari sumber

Ekspor [kredensial server](project-server.md#run-with-docker-compose) di shell
Anda dan jalankan:

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server` mengikat ke `127.0.0.1:27486` (dengan penemuan LAN
dinonaktifkan pada loopback) dan menulis data ke
`target/project-server-dev.sqlite` serta `target/project-server-dev.sqlite.blobs/`.

### Bangun image Docker

Server proyek memiliki workspace Cargo dan lockfile sendiri di bawah
`project-server/`. Bangun dari root repositori:

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Meneruskan `SHRIMPLY_BUILD_GIT_HASH` mengisi `--build-info` dan `GET /v1` agar
[pemeliharaan jarak jauh](project-server.md#remote-restart-and-upgrade) dapat
memverifikasi build yang disiapkan.

## Server Komputasi

### Jalankan dari sumber

Memerlukan Python 3.14 dan `uv`. Dari root repositori:

```console
$ make dev-compute-server
$ make compute-server-check
```

### Bangun image Docker

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

Teruskan `--build-arg CUDA_VERSION=13.0` untuk varian CUDA 13.0.
