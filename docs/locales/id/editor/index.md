# Pengeditan

Buat proyek, atur ukuran kanvas dan frame rate-nya, lalu tambahkan media ke
linimasa.

## Ruang kerja

**Pratinjau** menampilkan hasil edit. **Linimasa** mengatur susunan klip.
Pilih sebuah klip untuk mengubah pengaturannya di **inspektor**.

## Trek

| Trek | Isi |
| --- | --- |
| Video | Rekaman, gambar, teks, dan visual yang dihasilkan. Trek di atas digambar di atas trek di bawahnya. |
| Audio | Suara, rekaman audio, dan ucapan yang dihasilkan. |
| Subtitel | Subtitel berwaktu yang dapat Anda render atau [ekspor secara terpisah](#captions-and-plain-text). |
| Komentar | Catatan linimasa yang dikecualikan dari pratinjau dan ekspor. |

## Pengeditan linimasa

- Seret klip untuk memindahkannya. Seret tepinya untuk memangkasnya.
- Tekan <kbd>S</kbd> untuk membagi pada playhead atau <kbd>Q</kbd> untuk
  melakukan *ripple-trim*.
- Gunakan **Grup** untuk memindahkan klip terkait secara bersamaan atau
  **Lipat Sekuens** untuk menyarangkannya di linimasa.

## Media dan format yang didukung

Pindahkan playhead ke waktu mulai yang diinginkan, pilih trek tujuan, lalu
klik <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Tambah"> **Tambah**
pada kontrol trek tersebut untuk memilih
<img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/document-open-symbolic.svg" alt="Impor"> **Impor Media…**
atau **Impor Subtitel…**, atau seret berkas langsung ke linimasa. Jika beberapa
trek dari jenis tersebut dipilih, berkas akan dimasukkan ke semuanya.

Berkas video dan audio hanya dapat diimpor ke trek video atau audio. Berkas
WebVTT hanya dapat diimpor ke trek subtitel. Impor MKV dan WebM meminta
konfirmasi sebelum melakukan *remux* tanpa kehilangan kualitas ke MP4 di
direktori berkas sumber. MP4 yang sudah ada tidak pernah ditimpa. Linimasa
menggunakan MP4 baru tersebut, dan setelah impor berhasil, sebuah dialog
menawarkan untuk menyimpan atau menghapus berkas asli (menyimpan adalah
pilihan bawaan; membatalkan atau gagal tidak pernah menghapusnya).

### Format yang didukung

| Jenis | Format |
| --- | --- |
| Wadah video linimasa | MP4 dan MOV |
| Input video yang memerlukan remux | MKV dan WebM. Shrimply menyalin aliran terkompresi ke dalam MP4 dan menyisipkan berkas tersebut. Impor gagal untuk kodek, lampiran, atau data paket tambahan yang tidak kompatibel seperti transparansi VP9 WebM. |
| Kodek video | H.264/AVC, H.265/HEVC, AV1, VP8, VP9, dan kodek lain yang didukung oleh dekoder perangkat keras FFmpeg milik backend GPU aktif |
| RAW Kamera (pengaya opsional) | Blackmagic RAW (`.braw`) dan RED (`.r3d`) melalui [Kodek Nonfree](integrations/nonfree-codecs.md) |
| Gambar dan dokumen | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG, dan PDF |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus, dan WAV |
| Subtitel | WebVTT |
| Gambar berlapis | PSD dan Krita |
| Konten 3D | OBJ, GLB, dan PLY |
| Adegan eksternal dan prosedural | [Blender](integrations/blender.md), [Manim](integrations/manim.md), dan [Ebi](#ebi-clips) |

Pemutaran dan pendekodean video memerlukan GPU yang didukung. Lihat
[persyaratan platform](install.md). Untuk mengonversi linimasa yang ada dari
editor lain, lihat [Impor](import.md).

### Klip Ebi

Seret berkas `.ebi` ke trek video (ekstensi lama `.sanim` juga diterima).
Menyimpan skrip, modul yang diimpor, atau berkas data akan menyegarkan klip.
Perpanjang klip jika animasinya menjadi lebih panjang. Nilai yang diekspos
dengan [`reflect(...)`](../ebi/variables.md#reflected-inputs) muncul di
inspektor.

Di CLI, gunakan `shrimply ebi get --help` dan `shrimply ebi set --help` untuk
memeriksa atau mengubah parameter yang terefleksi.

### Membuat dan merekam media

- **Buat media:** Gunakan **Tambah** di titik kosong pada trek. Item baru
  berhenti sebelum klip berikutnya. Sintesis ucapan dan pembuatan video
  memerlukan [server komputasi](../compute-server/install.md).
- **Perekaman Layar:** Pada trek video, membuka pemilih tangkapan sistem dan
  berhenti sebelum klip berikutnya di trek tersebut.
- **Mikrofon:** Pada trek audio, merekam dari input bawaan.

Pemutaran berjalan maju selama perekaman, dan klip yang direkam dimulai pada
posisi playhead semula.

## Pengubah, keyframe, dan transisi

Pengubah dijalankan dari atas ke bawah. Pilih klip untuk melihat pengubah yang
tersedia di inspektor. Gunakan **Tempel Pengubah** untuk menggunakan kembali
tumpukan yang disalin pada klip lain.

- **Keyframe dan animasi:** Tambahkan keyframe di posisi playhead, lalu
  gunakan grafik keyframe untuk menyesuaikan pengaturan waktu dan *easing*.
  Gunakan [ekspresi properti](../ebi/expressions.md) untuk animasi prosedural.
- **Pemutaran:** Gunakan **Opsi → Pemutaran → Frame rate** untuk membatasi
  seberapa sering klip visual dan properti keyframe-nya diperbarui. Pilih
  **Asli** untuk irama normal sumber. Batasan ini berlaku di pratinjau dan
  ekspor, dan grafik keyframe tetap mempertahankan pengaturan waktu linimasanya.
  Panel Pemutaran juga menawarkan kecepatan dan pengulangan jika didukung.
- **Pengubah video:** Pengubah vektor bekerja pada jalur dan pengubah raster
  bekerja pada piksel. Pengubah yang mengonversi di antara keduanya mengubah
  pengubah apa saja yang dapat mengikutinya.
- **Transisi:** Seret ke dalam dari sudut **kiri atas** atau **kanan atas**
  klip video atau audio untuk menambahkan pemudaran masuk atau keluar, dan
  seret pegangan bagian dalam untuk mengubah ukurannya. Untuk menambahkan
  transisi di antara klip, klik **bagian atas potongan** tempat dua klip
  bersentuhan di trek yang sama (bersihkan pemudaran tepi terpisah terlebih
  dahulu), seret salah satu pegangan luar untuk mengubah ukurannya, atau klik
  untuk mengedit pengaturan di inspektor.

## Ekspor

<span id="export-types"></span>

### Video dan animasi

| Kodek video | Jenis berkas | Enkoder perangkat keras | Transparansi |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux dan Windows), VA-API (AMD dan Intel di Linux), VideoToolbox (macOS), MediaCodec (Android) | Tidak |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux dan Windows) | Tidak |
| VP8 | MKV, WebM, AVI | Hanya CPU | MKV dan WebM |
| VP9 | MP4, MKV, WebM, AVI | Hanya CPU | MKV dan WebM |
| ProRes | MOV, MKV, AVI | Hanya CPU | Profil 4444 dan 4444 XQ |
| PNG | MOV, MKV, AVI | Hanya CPU | Ya |
| QuickTime Animation | MOV | Hanya CPU | Ya |
| FFV1 | MP4, MOV, MKV, AVI | Hanya CPU | Ya |
| Animated PNG | APNG | Hanya CPU | Ya |
| GIF | GIF | Hanya CPU | Alpha Latar Belakang di bawah 128 |

Ketersediaan enkoder bergantung pada build dan perangkat Anda. H.264, H.265,
dan AV1 juga memiliki enkoder perangkat lunak. Android dapat menggunakan enkoder
perangkat lunak MediaCodec untuk H.264 dan H.265 jika perangkat menyediakannya.

### Audio

| Kodek audio | Berkas audio mandiri | Wadah video |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Tidak ada | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Tidak ada | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

### Subtitel dan teks biasa

| Format atau opsi | Output |
| --- | --- |
| **YTT** | Gaya YouTube, penempatan, ruby, dan rentang berwaktu. |
| **ASS** | Gaya, penempatan, rotasi, dan pemunculan berwaktu. Teks vertikal menjadi horizontal. |
| **WebVTT** | Penekanan, ruby, pengaturan waktu dalam cue, CSS yang didukung, dan penempatan. Teks yang diputar menjadi horizontal. |
| **SRT** | Teks dan penekanan. Ruby menjadi `base (annotation)`. |
| **TXT** | Teks subtitel dengan pemisah baris dan baris kosong di antara subtitel. |
| **Trek** | Gabungkan trek yang aktif atau ekspor satu berkas per trek sebagai `name-track-N.extension`. Subtitel kosong dilewati. |

<span id="command-line-rendering"></span>
Untuk rendering terminal *headless*, lihat [CLI](cli.md#render-a-project).
