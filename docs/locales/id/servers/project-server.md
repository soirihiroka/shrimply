# Server Proyek

Host proyek Shrimply bersama, riwayat revisi, media tersinkronisasi, dan sesi
tangkapan langsung di mesin lokal atau jarak jauh (port default `27486`).

## Jalankan dengan Docker Compose

Buat `project-server.env` berisi kredensial (akun ini mengakses semua proyek di
server):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Simpan `compose.yaml` di sebelah `project-server.env` dan mulai kontainer
dengan `docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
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

Konfigurasi ini mengikat ke `127.0.0.1:27486` untuk akses lokal atau reverse
proxy. Untuk akses LAN langsung dengan penemuan DNS-SD otomatis, ganti `ports`
dengan `network_mode: host` dan atur `SHRIMPLY_PROJECT_SERVER_NAME` agar Docker
tidak mengumumkan ID kontainer.

## Menghubungkan Shrimply

1. Buka **Pengaturan → Server → Server Proyek**, tambahkan URL server (seperti
   `http://127.0.0.1:27486`), lalu masuk, atau jalankan `shrimply project login`
   dari [CLI](../editor/cli.md). Nama host polos mencoba HTTPS terlebih dahulu,
   lalu HTTP pada port `27486`.
2. Pilih server di bawah **Lokasi** saat membuat proyek baru, atau buka proyek
   bersama yang sudah ada dari peluncur.

Di belakang reverse proxy, akhiri HTTPS dan teruskan `GET /v1`,
`/shrimply.project.v4.ProjectSignIn/*`, dan
`/shrimply.project.v4.ProjectService/*` melalui HTTP/2 teks biasa, sambil
menghapus awalan jalur URL apa pun.

## Proyek bersama dan riwayat versi

Kolaborator mempertahankan playhead dan pilihan masing-masing. Suntingan yang
tidak saling tumpang tindih digabungkan ke revisi terbaru secara otomatis;
pengeditan aktif memerlukan koneksi ke server.

- Gunakan **Simpan Sebagai** untuk mengekspor berkas `.shrimp` mandiri beserta
  folder `.media` di sebelahnya (pindahkan keduanya bersama-sama).
- Render adegan [Blender](../editor/integrations/blender.md) dan
  [Manim](../editor/integrations/manim.md) ke berkas media sebelum
  menambahkannya ke proyek bersama.
- **Pengaturan → Cache → Bersihkan** menghapus media yang diunduh secara lokal
  dan aset Ebi jarak jauh yang disematkan tanpa memengaruhi penyimpanan server.

### Riwayat versi CLI

Tingkatkan Shrimply dan server proyek secara bersamaan. Rujuk proyek bersama di
CLI dengan `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Hilangkan `--dry-run` untuk menerbitkan revisi yang dipulihkan sebagai head
baru (`--expected-head` membatalkan proses jika suntingan yang lebih baru masuk
sementara itu).

### Berkas teks proyek tertanam

Proyek dapat menyematkan skrip dan data teks di bawah jalur yang peka huruf
besar-kecil:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Skrip Ebi tertanam menyelesaikan impor relatif di dalam pohon berkas proyek, dan
aset HTTP jarak jauh yang diambil oleh skrip Ebi bersama disematkan di server
untuk semua kolaborator.

## Penyimpanan, konfigurasi, dan peningkatan

Kontainer menyimpan `/data/projects.sqlite` bersama
`/data/projects.sqlite.blobs/`. Untuk melakukan bind-mount direktori host
alih-alih volume bernama, buat direktori dapat ditulis oleh UID/GID `10001`
(misalnya, `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) dan
pasang di `/data`. Hentikan server sebelum mencadangkan atau memindahkan kedua
jalur secara bersamaan.

### Variabel lingkungan dan CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS` bernilai default `0.0.0.0:27486`; `DATABASE_PATH` bernilai
default `/data/projects.sqlite` di Docker (`--version` dan `--build-info`
mencetak metadata versi lalu keluar).

| Variabel | Wajib | Default | Deskripsi |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Ya | Tidak ada | Nama pengguna untuk masuk (tidak kosong, tanpa `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Ya | Tidak ada | Kata sandi untuk masuk (tidak kosong). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | Tidak | Nama host | Nama tampilan untuk katalog dan penemuan LAN (maks. 80 karakter). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | Tidak | Aktif (non-loopback) | Atur ke `0` untuk menonaktifkan DNS-SD LAN (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | Tidak | Nonaktif | Jalur soket Unix dari `packaging/project-server-maintenance.py` untuk mulai ulang/peningkatan jarak jauh. |
| `SHRIMPLY_BUILD_GIT_HASH` | Tidak | Tidak ada | SHA commit 40 karakter yang diperlukan untuk verifikasi pemeliharaan jarak jauh. |

### Mulai ulang dan peningkatan jarak jauh

Pada host Linux Docker Compose, jalankan pengelola pemeliharaan di samping
Compose:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Lakukan bind-mount `./project-server-maintenance:/maintenance` ke dalam
kontainer (pasang direktorinya, bukan berkas soketnya langsung), atur
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`, dan
teruskan `/shrimply.project.maintenance.v1.ProjectMaintenance/*` jika
menggunakan reverse proxy.

| Opsi | Default | Deskripsi |
| --- | --- | --- |
| `--compose-file` | Wajib | Jalur ke `compose.yaml`. |
| `--socket` | Wajib | Jalur host untuk soket Unix. |
| `--service` | `shrimply-project-server` | Nama layanan Compose. |
| `--server-uid` | `10001` | UID host yang diizinkan terhubung ke soket. |
| `--pull` | Nonaktif | Memeriksa registri setiap 5 menit untuk peningkatan (jika tidak, memeriksa image lokal setiap 15 detik untuk mulai ulang). |
