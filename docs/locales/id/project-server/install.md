# Instalasi Server Proyek

## Jalankan dengan Docker

Buat `project-server.env` dengan kredensial (akun ini mengakses semua proyek di server):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Simpan `compose.yaml` di sebelah `project-server.env` dan jalankan dengan `docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:dev
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

Ini melakukan bind ke `127.0.0.1:27486` untuk penggunaan lokal atau reverse proxy. Untuk akses LAN langsung dengan penemuan DNS-SD, ganti `ports` dengan `network_mode: host` dan atur `SHRIMPLY_PROJECT_SERVER_NAME` agar Docker tidak melaporkan ID kontainer.

## Penyimpanan

Server menyimpan `/data/projects.sqlite` (metadata dan teks tertanam) di samping `/data/projects.sqlite.blobs/` (media beralamat konten, diturunkan dengan menambahkan `.blobs` pada jalur basis data).

Untuk melakukan bind-mount direktori host alih-alih volume bernama, buat direktori tersebut dapat ditulisi oleh UID/GID kontainer `10001` (misalnya `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) dan mount di `/data` (serta secara opsional disk kedua di `/data/projects.sqlite.blobs`). Hentikan server sebelum mencadangkan atau memindahkan kedua jalur bersama-sama.

## Konfigurasi

### Variabel lingkungan

| Variabel | Wajib | Default | Deskripsi |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Ya | — | Nama pengguna untuk masuk (tidak kosong, tanpa `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Ya | — | Kata sandi untuk masuk (tidak kosong). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | Tidak | Nama host | Nama tampilan untuk `GET /v1`, katalog, dan penemuan LAN (maks. 80 karakter). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | Tidak | Aktif (non-loopback) | Atur ke `0` untuk menonaktifkan DNS-SD LAN (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | Tidak | Nonaktif | Jalur soket Unix dari `packaging/project-server-maintenance.py` untuk mulai ulang/peningkatan jarak jauh. |
| `SHRIMPLY_BUILD_GIT_HASH` | Tidak | — | SHA commit 40 karakter yang dilaporkan oleh `GET /v1` dan `--build-info` (wajib untuk pemeliharaan jarak jauh). |

### Argumen CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- `LISTEN_ADDRESS` secara default adalah `0.0.0.0:27486`.
- `DATABASE_PATH` secara default adalah `/data/projects.sqlite` di Docker.
- `--version` dan `--build-info` mencetak metadata versi/protokol lalu keluar.

## Hubungkan dari Shrimply

1. Tambahkan URL server (misalnya `http://127.0.0.1:27486`) di **Pengaturan → Server → Server Proyek** dan masuk (atau gunakan `shrimply project login`). Nama host polos akan mencoba HTTPS terlebih dahulu, lalu HTTP pada port `27486`.
2. [Buat atau buka proyek bersama](index.md#shared-projects) dari peluncur.

Di belakang reverse proxy, lakukan terminasi HTTPS dan teruskan `GET /v1`, `/shrimply.project.v4.ProjectSignIn/*`, serta `/shrimply.project.v4.ProjectService/*` melalui HTTP/2 cleartext (hapus awalan jalur URL apa pun).

## Mulai ulang dan peningkatan jarak jauh

Pada host Linux Docker Compose, jalankan pengelola pemeliharaan:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Lakukan bind-mount `./project-server-maintenance:/maintenance` ke dalam kontainer (bukan berkas soketnya itu sendiri), atur `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`, dan teruskan `/shrimply.project.maintenance.v1.ProjectMaintenance/*` jika menggunakan reverse proxy.

| Opsi | Default | Deskripsi |
| --- | --- | --- |
| `--compose-file` | Wajib | Jalur ke `compose.yaml`. |
| `--socket` | Wajib | Jalur host untuk soket Unix. |
| `--service` | `shrimply-project-server` | Nama layanan Compose. |
| `--server-uid` | `10001` | UID host yang diizinkan terhubung ke soket. |
| `--pull` | Nonaktif | Lakukan polling registri setiap 5 menit untuk pembaruan (jika tidak, memeriksa image lokal setiap 15 detik untuk mulai ulang). |
