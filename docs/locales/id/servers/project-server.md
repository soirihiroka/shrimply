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

Basis data desktop dan proyek bersama menggunakan grafik riwayat yang sama. Buka **Pengaturan Proyek → Riwayat** di editor atau **Properti → Riwayat** di peluncur. Grafik menampilkan semua cabang, dengan revisi terbaru di atas. Setiap titik adalah satu revisi. Ikuti garis berwarna ke bawah untuk melihat di mana sebuah cabang dimulai. **HEAD** menandai cabang yang terbuka dan bintang menandai cabang default.

Pilih revisi untuk melihat deskripsi dan perubahannya sejak induknya di bawah grafik. Setiap properti yang diedit menampilkan nilai lama dan baru secara bersamaan, misalnya **Lebar kanvas** 1920 → 1080. Pilih cabang atau checkpoint di bilah sisi untuk melompat ke sana. Klik kanan baris atau buka menu **⋮** untuk bekerja dengan revisi tersebut. **Bandingkan Dari Sini** menggunakan revisi yang dipilih sebagai titik awal hingga Anda berhenti membandingkan.

Gunakan panah untuk memperluas atau menciutkan editan. Titik percabangan tetap terlihat meskipun grupnya diciutkan. Grafik menampilkan editan yang diwariskan satu kali, pada cabang tempat editan itu dibuat.

- **Pratinjau** membuka salinan hanya baca di jendela desktop terpisah.
- **Beralih ke versi ini** membuka salinan revisi mana pun yang dapat diedit. Perubahan pertama yang Anda simpan akan membuat cabang pada revisi tersebut. Menutup tanpa mengedit tidak akan membuat cabang baru.
- Pilih revisi untuk membuka cabangnya, mengganti namanya, atau **Jadikan Default**. Mengubah default memengaruhi pembukaan berikutnya. Editor yang sudah bekerja pada suatu cabang tetap berada di sana.
- **Buat Checkpoint…** memberi revisi judul dan deskripsi opsional. Checkpoint mengelompokkan setiap editan sejak checkpoint sebelumnya, termasuk pekerjaan kolaborator. Editan selanjutnya membentuk grup di ujung cabang. Perluas grup mana pun untuk membandingkan, melakukan check out, atau membuat checkpoint pada editan individual. Perluasan hanya berlaku secara lokal pada tampilan Anda.
- Checkpoint muncul di setiap cabang yang menyertakan revisinya. Misalnya, menambahkan checkpoint pada revisi 20 di antara checkpoint pada revisi 10 dan 30 akan membagi grup menjadi 11–20 dan 21–30 pada riwayat linier. Menghapusnya akan menggabungkan kembali grup tersebut. Setiap revisi tetap tersedia.

Kolaborator pada satu cabang memiliki playhead dan pilihan yang independen. Shrimply secara otomatis menerapkan editan yang kompatibel ke revisi terbaru. Jika editan bersamaan mengalami konflik, **Simpan sebagai Cabang Baru** menyimpan draf Anda di cabang terpisah dan membukanya. **Muat Ulang Cabang** meminta konfirmasi sebelum mengganti draf Anda dengan versi bersama. Pengeditan aktif memerlukan koneksi server. Setiap revisi memiliki paling banyak satu induk. Tidak ada penggabungan lintas cabang.

- **Simpan Sebagai…** menyimpan revisi bersama saat ini sebagai proyek `.shrimplydb` lokal baru atau rekam jepret `.shrimp`. Riwayat server tetap berada di server. Simpan folder `.media` yang berdampingan bersama file yang disimpan.
- Adegan [Blender](../editor/integrations/blender.md) dan [Manim](../editor/integrations/manim.md) hanya didukung dalam proyek desktop lokal—keduanya menjalankan alat lokal eksternal dan bergantung pada impor lokal atau aset eksternal yang tidak dibundel di server. Render keduanya ke file media sebelum menambahkannya ke proyek bersama.
- **Pengaturan → Cache → Bersihkan** menghapus media yang diunduh secara lokal dan aset Ebi jarak jauh yang disematkan tanpa memengaruhi penyimpanan server.

### Riwayat versi CLI

Tingkatkan versi Shrimply dan Project Server secara bersamaan. Akses proyek bersama di CLI dengan `SERVER_URL#PROJECT_UUID` untuk mengikuti cabang defaultnya saat ini.

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history branches
shrimply --project "$shared_project" project history list --grouped
shrimply --project "$shared_project" project history checkout --revision 8
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history checkpoint --revision 12 --name 'Review cut' --description 'Trimmed the opening scene'
shrimply --project "$shared_project" --dry-run project history remove-checkpoint --revision 12
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Gunakan `target` yang dikembalikan dari `checkout` atau `branches` sebagai argumen `--project` berikutnya untuk tetap berada di cabang tersebut. Checkout membuat target baru setiap kali dijalankan. Gunakan kembali target yang sama untuk terus mengeditnya. Gunakan `project history rename-branch --branch UUID --name NAME` dan `project history make-default --branch UUID` dengan ID cabang dari `branches`. Hilangkan `--grouped` untuk mencantumkan setiap editan.

Hilangkan `--dry-run` pada `restore` untuk memublikasikan revisi yang dipulihkan sebagai head baru (`--expected-head` membatalkan jika ada editan lebih baru yang masuk sementara waktu).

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

Kontainer menyimpan `/data/projects.sqlite` berdampingan dengan `/data/projects.sqlite.blobs/`. Untuk melakukan bind-mount direktori host alih-alih volume bernama, buat direktori tersebut dapat ditulis oleh UID/GID `10001` (misalnya, `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) dan mount di `/data`. Hentikan server sebelum mencadangkan atau memindahkan kedua jalur secara bersamaan.

Tingkatkan versi editor dan server secara bersamaan untuk protokol proyek 7. Cadangkan kedua jalur sebelum pertama kali dijalankan. Peningkatan ini menempatkan revisi yang ada pada **Main**, mempertahankan ID-nya, dan mengubah nama versi yang ada menjadi checkpoint. Untuk membatalkan peningkatan, pulihkan basis data dan blob sebelum peningkatan secara bersamaan.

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
