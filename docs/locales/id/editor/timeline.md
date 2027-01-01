# Linimasa

## Trek

| Trek | Isi |
| --- | --- |
| Video | Rekaman, gambar, teks, bentuk, gambar Paint, adegan 3D, dan klip prosedural. Trek di atas digambar di atas trek di bawahnya. |
| Audio | Musik, dialog, rekaman suara, dan ucapan yang dihasilkan. |
| Subtitel | Subtitel berwaktu yang dapat Anda render di video atau [ekspor secara terpisah](export.md#captions-and-plain-text). |
| Komentar | Catatan linimasa berkode warna yang dikecualikan dari pratinjau dan ekspor. |

Klik <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Tambah"> **Tambah**
di header trek (atau seret berkas dari pengelola berkas atau Wadah Media) untuk menempatkan
media di posisi playhead. Jika beberapa trek dengan jenis yang sama dipilih, berkas
akan ditambahkan ke masing-masing trek tersebut. Item yang baru dibuat berhenti sebelum klip berikutnya pada
trek itu.

Untuk mengubah subtitel menjadi teks yang dapat diedit, pilih satu atau lebih subtitel, klik kanan salah satunya, lalu pilih **Ubah menjadi klip teks**. Setiap subtitel yang dipilih berpindah ke track video baru untuk track sumbernya dan mempertahankan waktu mulai dan selesainya. Subtitel yang tidak dipilih tetap di tempatnya.

Untuk mengganti seluruh track subtitel, klik kanan headernya dan pilih **Ubah menjadi trek video**. Teks yang dikonversi muncul di video dan tidak lagi disertakan dalam ekspor subtitel. Urungkan akan memulihkan subtitel asli.

## Rel alat dan mode tabrakan seret

Rel vertikal di tepi paling kiri linimasa mengontrol pelekatan (*snapping*),
alat penunjuk, dan perilaku saat klip yang diseret tumpang tindih dengan klip yang ada:

| Grup | Alat | Pintasan | Perilaku |
| --- | --- | --- | --- |
| Pelekatan | Magnet | <kbd>N</kbd> | Melekatkan pemindahan, pemangkasan, dan pemotongan ke playhead, tepi klip, siklus pengulangan, serta [ketukan yang terdeteksi](#beat-detection). |
| Kursor | Penunjuk | <kbd>V</kbd> | Pilih, seret, dan pangkas klip (<kbd>Alt+X</kbd> beralih antara Penunjuk dan Potong). |
| Kursor | Potong | <kbd>C</kbd> | Klik klip untuk membaginya pada bingkai tersebut. |
| Mode seret | Timpa / Sisipkan | <kbd>Alt+O</kbd> | Memangkas atau membagi klip di bawahnya di tempat Anda menjatuhkan klip. |
| Mode seret | Blokir | <kbd>Alt+B</kbd> | Menghentikan klip yang diseret di tepi klip tetangga pada trek yang sama. |
| Mode seret | Trek Baru | <kbd>Alt+N</kbd> | Menempatkan klip yang bertabrakan ke trek baru alih-alih menimpa. |

## Pengeditan, grup, dan sekuens terlipat

- Seret tepi kiri atau kanan klip untuk memangkas, tekan <kbd>S</kbd> untuk membagi semua
  trek pada playhead (<kbd>Ctrl+K</kbd> / <kbd>⌘K</kbd> hanya membagi klip
  yang dipilih), atau tekan <kbd>Q</kbd> dan <kbd>W</kbd> untuk melakukan *ripple-trim* awal atau akhir klip
  hingga ke playhead.
- Pilih klip (atau klik celah kosong pada trek) lalu tekan <kbd>D</kbd> atau
  <kbd>Delete</kbd> untuk menghapus; gunakan <kbd>Shift+D</kbd> atau <kbd>Shift+Delete</kbd>
  untuk *ripple-delete* dan menutup celah. Di desktop, klik kanan klip audio lalu
  pilih **Hapus Bagian Hening** untuk memotong bagian hening secara otomatis.
- Tekan <kbd>Ctrl+G</kbd> / <kbd>⌘G</kbd> untuk mengelompokkan klip agar bergerak bersamaan
  (<kbd>Ctrl+Shift+G</kbd> / <kbd>⌘⇧G</kbd> memisahkan grup).
- Klik kanan klip yang dipilih lalu pilih **Lipat Sekuens** untuk menyarangkannya secara langsung di
  linimasa. Di dalam sekuens terlipat yang dibuka, klik kanan untuk menambah trek di atas
  atau di bawah, memindahkan klip keluar lagi, atau pilih **Putuskan Tautan Folder** untuk memisahkan
  salinan independen.

## Deteksi ketukan

Shrimply dapat menganalisis klip ritme dan musik untuk menggambar garis birama dan ketukan melintasi
linimasa guna pengeditan yang selaras dengan ketukan.

![Kisi deteksi ketukan yang menampilkan garis birama hijau solid bertitik setiap empat ketukan dan garis ketukan hijau putus-putus](../img/editor-beat-grid.svg)


### Mengaktifkan pelekatan ketukan

Pelekatan ketukan menggunakan analisis per klip bersama pelekatan linimasa:

1. Pilih klip audio berbasis berkas dan aktifkan **Deteksi Ketukan** pada
   tab Efek di inspektor (atau klik kanan klip audio di linimasa lalu
   pilih **Aktifkan Deteksi Ketukan**).
2. Nyalakan Magnet (<kbd>N</kbd>) di rel alat.
3. Klik kanan header di sebelah kiri penggaris waktu untuk membuka menu Linimasa.
   Pastikan **Tampilkan ketukan** aktif (bawaan).

### Membaca dan menghapus penanda ketukan

- Setiap ketukan ke-4 (satu birama) menggambar garis hijau solid melintasi trek dengan titik hijau
  pada klip audio; ketukan di antaranya menggambar garis hijau putus-putus. Memperkecil tampilan
  akan menyembunyikan garis ketukan terlebih dahulu, lalu garis birama pada tingkat zoom lebar.
- Penanda secara otomatis mengikuti [kecepatan pemutaran](effects.md#built-in-clip-cards) klip
  (termasuk pemutaran terbalik) dan mode pengulangan, serta melekat pada kisi bingkai
  proyek.
- Klip tanpa ritme yang stabil akan melaporkan *Tidak ada ketukan andal yang terdeteksi*. Penanda ketukan
  bersifat otomatis dan tidak dapat diseret manual; nonaktifkan **Deteksi Ketukan** pada
  klip untuk menghapusnya.

## Perekaman dan tangkapan langsung

- Pindahkan playhead ke waktu mulai dan klik ikon Rekam di header track video atau audio. Pemutaran berjalan selama perekaman dan berhenti secara otomatis sebelum klip berikutnya di track tersebut.
- Klik kanan ikon Rekam pada track untuk memilih antara input mikrofon, **Perekaman Layar** (desktop), atau input kamera (web).
- Pilih **Tambah → Tambah klip… → Video Langsung** atau **Mikrofon Langsung** untuk menempatkan slot perekaman yang dapat digunakan kembali di timeline dan mengontrol perekaman dari Inspektor.
- Di Android, pilih klip **Video Langsung** dan pilih kamera di **Input Langsung**. Ketuk **Aktifkan Kamera** untuk proyek lokal atau **Bagikan Kamera dengan Proyek** untuk proyek bersama. Izinkan akses kamera dan ketuk **Rekam Klip**. Perekaman hanya berupa video. Meninggalkan editor akan menghentikan kamera.

## Pintasan papan ketik dan preset

Tekan <kbd>Ctrl+?</kbd> / <kbd>⌘?</kbd> (atau pilih **Pintasan** dari
menu proyek) untuk mencari dan menyesuaikan pintasan di kesembilan cakupan, atau
mengimpor dan mengekspor berkas `shrimply-shortcuts.toml`. Pemilih preset mencakup
Shrimply (bawaan), Premiere Pro, DaVinci Resolve, Final Cut Pro, Kdenlive,
VEGAS Pro, CapCut, Windows, dan Bog.

| Pintasan bawaan | Tindakan |
| --- | --- |
| <kbd>Space</kbd>, <kbd>K</kbd>, <kbd>L</kbd> | Putar/Jeda, Jeda, dan Putar maju (tekan <kbd>L</kbd> lagi untuk mempercepat) |
| <kbd>Left</kbd> / <kbd>Right</kbd> (<kbd>Shift</kbd> untuk ±5) | Geser 1 bingkai (atau 5 bingkai) |
| <kbd>Up</kbd> / <kbd>Down</kbd> | Lompat ke titik edit sebelumnya atau berikutnya |
| <kbd>S</kbd> / <kbd>Ctrl+K</kbd> (<kbd>⌘K</kbd>) | Bagi semua trek / bagi klip terpilih di playhead |
| <kbd>Q</kbd> / <kbd>W</kbd> | *Ripple-trim* awal atau akhir klip ke playhead |
| <kbd>D</kbd> / <kbd>Shift+D</kbd> | Hapus pilihan atau celah / *ripple-delete* pilihan |
| <kbd>Ctrl+D</kbd> (<kbd>⌘D</kbd>) / <kbd>Ctrl+R</kbd> (<kbd>⌘R</kbd>) | Gandakan pilihan / ubah kecepatan klip |
| <kbd>Ctrl+Shift+V</kbd> (<kbd>⌘⇧V</kbd>) | Ganti Properti pada klip yang dipilih |
| <kbd>Z</kbd> / <kbd>F11</kbd> (<kbd>⌘⌃F</kbd>) | Alihkan zoom linimasa / pratinjau layar penuh |
