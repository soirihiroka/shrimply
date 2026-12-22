# Media

## Menambahkan berkas dan format yang didukung

Seret berkas ke [Linimasa](timeline.md) atau Baki Media, atau pilih sebuah trek
dan pilih **Tambah → Impor Media…** (atau **Impor Subtitel…** pada trek
subtitel). Berkas video dan audio masuk ke trek video atau audio; berkas WebVTT
masuk ke trek subtitel.

### Menempelkan tautan media

Di desktop, tempel tautan di linimasa dan pilih **Tempel teks** atau **Tempel media**. Media yang diimpor menyimpan URL sumber. YouTube dan X menggunakan [yt-dlp](https://github.com/yt-dlp/yt-dlp#update) yang terpasang di komputer. Perbarui melalui pengelola paket. Untuk halaman Pixabay, pilih unduhan di peramban.

### Remuxing MKV dan WebM

Membuka berkas `.mkv` atau `.webm` akan meminta konfirmasi sebelum menyalin
alirannya tanpa kehilangan kualitas ke berkas `.mp4` baru di folder yang sama
(berkas `.mp4` yang sudah ada tidak pernah ditimpa). Setelah dimasukkan, dialog
menawarkan untuk menyimpan atau menghapus berkas asli; menyimpannya adalah
bawaan, dan membatalkan atau gagal tidak pernah menghapusnya. Berkas dengan
kodek yang tidak kompatibel, lampiran, atau paket alfa VP9 tidak dapat di-remux.

### Format yang didukung

| Kategori | Format |
| --- | --- |
| Wadah video linimasa | MP4 dan MOV |
| Input video yang di-remux | MKV dan WebM (disalin tanpa kehilangan kualitas ke MP4 saat impor) |
| Kodek video | H.264/AVC, H.265/HEVC, AV1, VP8, VP9, dan kodek yang didukung oleh dekoder perangkat keras FFmpeg backend GPU Anda |
| RAW Kamera (pengaya desktop) | RED R3D (`.r3d`) dan Blackmagic RAW (`.braw`) melalui [Codec Nonfree](integrations/nonfree-codecs.md) |
| Gambar dan dokumen | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG, dan PDF |
| Karya seni berlapis | Photoshop (`.psd`) dan Krita (`.kra`, statis atau animasi) |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus, dan WAV |
| Subtitel | WebVTT (`.vtt`) |
| Konten 3D | OBJ, GLB, PLY, dan 3D Gaussian Splatting |
| Adegan prosedural dan eksternal | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`), dan [Manim](integrations/manim.md) (`.py`) |

Untuk mengonversi proyek dari editor video lain, lihat [Impor](import.md). Untuk
klip ucapan, video, dan audio yang dihasilkan AI, lihat
[AI Lokal](integrations/local-ai.md) dan [Google AI](integrations/google-ai.md).

## Krita dan gambar berlapis

Klip PSD dan `.kra` menampilkan sakelar visibilitas lapisan individual di
Inspektor. Berkas `.kra` animasi menggunakan frame rate dan rentang pemutaran
yang disimpan di Krita, termasuk frame terakhir:

- Buka **Krita → Mode** di Inspektor untuk beralih antara **Video** (memutar
  gambar cel, keyframe opasitas, dan masker Free Transform animasi) dan **Frame
  Tunggal** (membekukan frame dan masker transformasi yang aktif saat berkas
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

Impor berkas `.obj`, `.glb`, `.ply`, atau 3D Gaussian Splatting ke trek video,
atau buat adegan kosong dengan **Tambah → Tambah klip… → Adegan 3D**. Pada
adegan `.obj`, tambahkan lampu, bidang tanah, dan primitif 3D melalui
[pengubah Adegan 3D](effects.md#modifier-catalog). Untuk mencocokkan kamera 3D
dengan rekaman langsung di trek lain, lihat
[pelacakan kamera 3D](integrations/local-ai.md#segmentation-tracking-and-ocr).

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
