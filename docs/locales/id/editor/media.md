# Media

## Menambahkan berkas dan format yang didukung

Seret berkas ke [Linimasa](timeline.md) atau Baki Media, atau pilih sebuah trek
dan pilih **Tambah → Impor Media…** (atau **Impor Subtitel…** pada trek
subtitel). Berkas video dan audio masuk ke trek video atau audio; berkas WebVTT
masuk ke trek subtitel.

### Menempelkan tautan media

Di desktop, tempel tautan video YouTube atau X (Twitter) atau tautan file Pixabay langsung di timeline. **Tempel teks** menyisipkan teks asli di playhead. **Tempel media** mengimpor satu file di posisi tersebut dan mencatat tautan publiknya di bawah **URL Sumber** di Pustaka Media. Proyek bersama mengunggah file yang diimpor melalui sinkronisasi normal.

- **YouTube dan X** menggunakan [executable yt-dlp](https://github.com/yt-dlp/yt-dlp#installation) di PATH Anda. Untuk menggunakan instalasi tertentu, masukkan jalur absolutnya di **Pengaturan → Integrasi → yt-dlp**. Flatpak menggunakan instalasi host. Instal FFmpeg untuk menggabungkan audio dan video. Untuk dukungan YouTube penuh, instal [yt-dlp-ejs dan runtime yang didukung](https://github.com/yt-dlp/yt-dlp/wiki/EJS) seperti Deno atau Node.js. Executable yt-dlp resmi sudah menyertakan yt-dlp-ejs. Shrimply mengabaikan file konfigurasi yt-dlp pribadi dan mengimpor satu video yang direkam.
- **Pixabay** mendukung file media langsung di `cdn.pixabay.com` dan tautan unduhan di bawah `pixabay.com/get/`. Halaman item Pixabay tidak dapat diimpor sebagai media.

Shrimply menjalankan yt-dlp yang terinstal untuk setiap penempelan media YouTube atau X. Jika suatu situs berubah, [perbarui yt-dlp](https://github.com/yt-dlp/yt-dlp#update) dengan manajer paket yang Anda gunakan untuk menginstalnya, atau jalankan `yt-dlp -U` untuk biner mandiri resmi. Anda dapat terus menggunakan versi Shrimply yang sama.

### Remuxing MKV dan WebM

Anda dapat menambahkan file MKV dan WebM langsung ke timeline. Saat Anda [mengimpor timeline](interchange.md) dari editor lain, Shrimply menyalin stream ke file MP4 atau MKV yang kompatibel. File asli tetap berada di tempatnya. Jika penyalinan akan menghilangkan track, saluran alfa, atau data paket tambahan, impor akan berhenti.

### Format yang didukung

| Kategori | Format |
| --- | --- |
| Wadah video linimasa | MP4, MOV, MKV, WebM |
| Kodek video | H.264/AVC, H.265/HEVC, AV1, VP8, VP9, dan kodek yang didukung oleh dekoder perangkat keras FFmpeg backend GPU Anda |
| RAW Kamera (pengaya desktop) | RED R3D (`.r3d`) dan Blackmagic RAW (`.braw`) melalui [Codec Nonfree](integrations/nonfree-codecs.md) |
| Gambar dan dokumen | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG, dan PDF |
| Karya seni berlapis | Photoshop (`.psd`) dan Krita (`.kra`, statis atau animasi) |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus, dan WAV |
| Subtitel | WebVTT (`.vtt`) |
| Konten 3D | OBJ, GLB, PLY, dan 3D Gaussian Splatting |
| Adegan prosedural dan eksternal | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`), dan [Manim](integrations/manim.md) (`.py`) |

Untuk mengonversi proyek dari editor video lain, lihat [Impor](interchange.md). Untuk
klip ucapan, video, dan audio yang dihasilkan AI, lihat
[AI Lokal](integrations/local-ai.md) dan [Google AI](integrations/google-ai.md).

## Krita dan gambar berlapis

Klip PSD dan `.kra` menampilkan sakelar visibilitas lapisan individual di
Inspektor. Berkas `.kra` animasi menggunakan frame rate dan rentang pemutaran
yang disimpan di Krita, termasuk frame terakhir:

- Buka **Krita → Mode** di Inspektor untuk beralih antara **Video** (memutar
  gambar cel, keyframe opasitas, dan masker Free Transform animasi) dan **Satu bingkai** (membekukan frame dan masker transformasi yang aktif saat berkas
  disimpan, sambil mempertahankan durasi klip dan sakelar lapisan).
- Tautan audio Krita diabaikan (impor berkas musik latar secara terpisah ke trek
  audio). Masker warp, cage, liquify, dan mesh tidak didukung.

## Klip Ebi

Seret berkas `.ebi` ke trek video, atau buat skrip tertanam dari **Baki Media →
+ → Berkas Ebi Baru** (berkas `.sanim` lama juga berfungsi). Menyimpan skrip,
modul yang diimpor, atau berkas data akan memuat ulang klip secara otomatis:

- Nilai yang dideklarasikan dengan [`reflect(...)`](../ebi/variables.md#reflected-inputs)
  muncul sebagai kontrol Inspektor di Efek, dan nilai `export` / `sig` terhubung
  antar klip di bawah Signals (atau melalui `shrimply ebi get` dan `shrimply ebi set`).
- Beralih ke **Sumber** di Inspektor untuk mengedit skrip (dan aktifkan
  **Pratinjau** untuk memutar adegan terisolasi), atau buka
  [Scopes](index.md#scopes-and-audio-monitor) untuk memeriksa Pohon Elemen Ebi
  langsung dan memilih elemen di kanvas.
- Penanda bernama [`wait_until("cue", at=...)`](../ebi/animation.md#sync-with-narration)
  muncul di sepanjang tepi bawah klip. Seret penanda cue secara horizontal di
  linimasa (atau edit cap waktunya di Inspektor) untuk mengatur ulang jeda agar
  sesuai narasi tanpa menggeser cue berikutnya.

## Konten 3D

Impor file `.obj`, `.glb`, `.ply`, atau 3D Gaussian Splatting ke track video, atau buat adegan kosong dengan **Tambah → Tambah klip… → Adegan 3D**. Pada adegan `.obj`, tambahkan lampu, bidang dasar, dan primitif 3D melalui [pengubah Adegan 3D](effects.md#modifier-catalog). Untuk mencocokkan kamera 3D dengan rekaman langsung di track lain, lihat [pelacakan kamera 3D](integrations/local-ai.md#segmentation-tracking-and-ocr).

Pilih klip Adegan 3D dan buka **Gaya Render → Renderer Adegan** untuk memilih cara Shrimply menggambar adegan di pratinjau dan ekspor. **Pelacakan sinar** adalah defaultnya. Ini mendukung semua jenis kamera, pencahayaan lingkungan, bidang dasar, bayangan, pantulan, serta shader PBR, Toon, dan Depth.

Dengan kamera perspektif atau ortografis, pilih **Rasterisasi** untuk mesh dengan uji kedalaman, bentuk 3D, dan teks 3D. Mode ini menggunakan pencahayaan difus, warna vertex, dan tekstur warna dasar. Untuk kamera yang dilacak, proyeksi harus tetap perspektif di seluruh klip. Beralih kembali ke **Pelacakan sinar** untuk memulihkan pengaturan ray-tracing yang tersimpan.

## Subtitel

Tambahkan trek subtitel dan seret berkas `.vtt` ke dalamnya (**Tambah → Impor
Subtitel…**), buat cue secara manual, atau transkripsikan trek audio dengan
[ucapan-ke-teks AI Lokal](integrations/local-ai.md#speech-and-voice):

- Pilih klip subtitel untuk mengedit teks dan arah penulisannya (Horizontal,
  Vertikal RTL, Vertikal LTR, Diputar LTR, Diputar RTL) di **Teks**.
- Aktifkan penimpaan Tata Letak dan Tampilan per klip (fon, skala, warna
  teks/latar belakang, dan gaya tepi) di **Efek**.
- Atur ukuran fon dan latar belakang subtitel untuk seluruh proyek di
  **Pengaturan → Tampilan**, tag bahasa trek di **Trek**, dan opsi keluaran
  subtitel di [Ekspor](export.md#captions-and-plain-text).
