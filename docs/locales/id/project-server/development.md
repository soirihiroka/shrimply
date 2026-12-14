# Pengembangan Server Proyek

## Jalankan dari sumber

Ekspor [kredensial server](install.md#run-with-docker) di shell Anda dan jalankan
perintah ini dari root repositori.

```console
$ make dev-project-server
```

Server melakukan bind ke `127.0.0.1:27486` (dengan penemuan LAN dinonaktifkan pada loopback)
dan menyimpan data di `target/project-server-dev.sqlite` serta
`target/project-server-dev.sqlite.blobs/`. Gunakan volume penyimpanan baru untuk
proyek protokol 6. Jalankan `make project-server-check` untuk melakukan lint pada server Rust.

## Bangun image Docker

Bangun kontainer dari root repositori. Server menggunakan workspace Cargo dan
lockfile-nya sendiri di bawah `project-server/`.

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Meneruskan `SHRIMPLY_BUILD_GIT_HASH` akan mengisi `--build-info` dan `GET /v1` sehingga
pemeliharaan jarak jauh dapat memverifikasi build yang disiapkan. Gunakan `shrimply-project:local`
sebagai image di [berkas Compose atau perintah Docker](install.md#run-with-docker) Anda.
