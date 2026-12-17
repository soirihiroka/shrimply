# Ekspor

Klik **Ekspor** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) di bilah atas untuk merender
linimasa menjadi berkas video, animasi, audio, atau subtitel.

## Linimasa yang dapat diedit

Di desktop, pilih format linimasa di **Ekspor → Jenis berkas**. Simpan berkas sumber bersama linimasa dan tautkan kembali jika dipindahkan.

Mengekspor potongan dan tautan ke media lokal. Efek, judul, takarir, dan sekuens bersarang tidak disertakan.

- **Final Cut Pro 7 XML** (`.xml`) — Adobe Premiere Pro, DaVinci Resolve
- **Final Cut Pro XML** (`.fcpxml`) — Final Cut Pro
- **OpenTimelineIO** (`.otio`) — DaVinci Resolve, Kdenlive
- **CMX 3600 EDL** (`.edl`) — Hanya potongan video. Aktifkan satu trek video saja. Audio dan efek tidak disertakan.

<span id="export-types"></span>

## Video dan animasi

Semua kodek video kecuali GIF, Animated PNG, PNG, QuickTime Animation, dan FFV1
memerlukan lebar dan tinggi kanvas genap (habis dibagi 2).

| Kodek video | Wadah | Enkoder perangkat keras | Transparansi |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux dan Windows), VA-API (AMD dan Intel di Linux), VideoToolbox (macOS), MediaCodec (Android), WebCodecs (Web) | Tidak |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux dan Windows), WebCodecs (Web) | Tidak |
| VP8 | MKV, WebM, AVI | CPU (ditambah WebCodecs jika didukung) | MKV dan WebM (desktop) |
| VP9 | MP4, MKV, WebM, AVI | CPU (ditambah WebCodecs jika didukung) | MKV dan WebM (desktop) |
| ProRes | MOV, MKV, AVI | Hanya CPU | Profil 4444 dan 4444 XQ |
| PNG | MOV, MKV, AVI | Hanya CPU | Ya |
| QuickTime Animation | MOV | Hanya CPU | Ya |
| FFV1 | MP4, MOV, MKV, AVI | Hanya CPU | Ya |
| Animated PNG | APNG | Hanya CPU | Ya |
| GIF | GIF | Hanya CPU | Alfa latar belakang di bawah `128` |

H.264, H.265, dan AV1 juga menyertakan enkoder cadangan CPU di desktop, dan
Android dapat beralih ke enkoder MediaCodec perangkat lunak jika disediakan oleh
perangkat. Di [editor Web](web.md), dialog ekspor memvalidasi resolusi dan frame
rate terhadap kemampuan WebCodecs peramban sebelum melakukan penyandian.

### Ekspor satu frame

Untuk menangkap gambar PNG diam pada posisi playhead saat ini tanpa membuka
dialog Ekspor, klik kanan klip video atau trek video di linimasa lalu pilih
**Salin Frame** atau **Simpan Frame…**.

## Audio

Untuk mengekspor klip audio yang dipilih secara langsung, klik kanan klip
tersebut di linimasa dan pilih **Ekspor Audio…**, atau pilih format khusus audio
di dialog **Ekspor** utama:

| Kodek audio | Berkas audio mandiri | Wadah video |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Tidak ada | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Tidak ada | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

## Subtitel dan teks biasa

Wadah video dapat menyematkan aliran subtitel secara langsung (`MOV_TEXT` di
MP4/MOV, `WebVTT` di WebM, `SubRip` di MKV), atau Anda dapat mengekspor berkas
subtitel mandiri:

| Format atau opsi | Output |
| --- | --- |
| YTT | Gaya YouTube, penempatan, anotasi ruby, dan rentang berwaktu. |
| ASS | Gaya, penempatan, rotasi, dan pemunculan berwaktu (teks vertikal menjadi horizontal). |
| WebVTT | Penekanan, ruby, pengaturan waktu dalam cue, CSS yang didukung, dan penempatan (teks yang diputar menjadi horizontal). |
| SRT | Teks dan penekanan (ruby menjadi `base (annotation)`). |
| TXT | Teks biasa dengan pemisah baris dan baris kosong di antara cue. |
| Trek | Gabungkan trek yang aktif ke dalam satu berkas atau ekspor `name-track-N.ext` per trek (cue kosong dilewati). |

<span id="command-line-rendering"></span>
Untuk rendering terminal *headless*, lihat [CLI](cli.md#render-a-project).
