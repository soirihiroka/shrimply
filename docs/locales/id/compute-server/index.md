# Cara Kerja

Server komputasi (`compute-server/src/main.py`) menjalankan beban kerja ML dan visi di luar proses editor melalui HTTP menggunakan payload MessagePack dan event yang di-stream (`queued`, `progress`, `result`, `error`; protokol 4.1).

## Endpoint

| Endpoint | Tujuan | Perangkat |
| --- | --- | --- |
| `GET /` | Status server, versi protokol, kapabilitas, perangkat Torch, dan beban | — |
| `GET /tts/models`, `/pneuma/models`, `/video-generation/models` | Katalog model yang tersedia | — |
| `PUT /compute/device?device=<id>` | Pilih perangkat aktif (`cpu`, `cuda:0`, …) | — |
| `PUT /compute/jobs/{job_id}/heartbeat`, `DELETE /compute/jobs/{job_id}` | Keepalive dan pembatalan job (dicocokkan berdasarkan header UUID `Shrimply-Job-ID`) | — |
| `POST /transcriptions` | Ucapan-ke-teks (Parakeet, Qwen3 ASR, Whisper, Distil-Whisper); indeks segmen 16 kHz | CUDA atau CPU |
| `POST /speech` | Teks-ke-ucapan (Qwen3 TTS, IndexTTS 2 / 2.5); mengembalikan WAV | CUDA atau CPU |
| `POST /pneuma/conversions` | Konversi suara (Pneuma, bobot `.safetensors`/`.pth` lokal); mengembalikan WAV | CUDA atau CPU |
| `POST /ocr` | Pengenalan teks pratinjau (`PP-OCRv6-small`) dari satu PNG | CUDA atau CPU |
| `POST /sam2/analyses` | Segmentasi video (SAM 2.1) dari arsip frame | CUDA atau CPU |
| `POST /3dtracking/analyses` | Pelacakan kamera 3D (COLMAP, VGGT-SLAM) dari arsip frame | COLMAP: CUDA/CPU; VGGT-SLAM: CUDA |
| `POST /video-generations` | Pembuatan video (MiniMax H3, Wan 2.1 / 2.2) | Hanya CUDA |

## Format dan batas media

Endpoint audio menerima audio terenkode (`{kind: "encoded", data: <bytes>}`, didekode melalui PyAV/FFmpeg) atau PCM float32 little-endian berselang-seling (`{kind: "pcm", data: <bytes>, sample_rate, channels}`). Gambar menggunakan dekoder raster Pillow (ditransposisi EXIF ke RGB; EPS, PDF, PSD, dan WMF ditolak).

- **Audio:** Batas dekode 512 MiB; batas unggah 512 MiB untuk transkripsi; batas unggah 64 MiB untuk TTS (referensi maks 15 detik) dan konversi suara.
- **OCR:** PNG hingga 64 MiB dan 35.389.440 piksel.
- **Pembuatan video:** 256 MiB per item referensi, total media gabungan 512 MiB.
- **Arsip frame:** Arsip maks 8 GiB (SAM 2: frame 1024×1024, 16 MiB/frame; pelacakan 3D: 64 MiB/frame JPEG).

Lihat [Lisensi](licenses.md) untuk ketentuan AGPL dan bobot model.
