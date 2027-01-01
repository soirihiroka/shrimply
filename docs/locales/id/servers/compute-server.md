# Server Komputasi

Jalankan model ucapan, OCR, segmentasi video, pelacakan kamera 3D, dan pembuatan
video Shrimply di mesin Linux x86-64 lokal atau jarak jauh. Di antarmuka editor,
server komputasi muncul di **Pengaturan → Server → Server Inferensi**.

## Menjalankan dengan Docker Compose

Di Linux x86-64, instal Docker beserta Compose. Akselerasi GPU memerlukan
NVIDIA Container Toolkit dan
[Docker Compose 2.30.0 atau lebih baru](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Simpan [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
di direktorinya sendiri:

```docker-compose
name: server

services:
  server:
    image: ghcr.io/soirihiroka/shrimply-compute:${SHRIMPLY_SERVER_TAG:-tumbleweed}
    gpus: all
    network_mode: host
    environment:
      SHRIMPLY_SERVER_PORT: ${SHRIMPLY_SERVER_PORT:-27487}
    volumes:
      - ./.docker/huggingface:/root/.cache/huggingface
      - ./.docker/pneuma/models:/app/models
    healthcheck:
      test: curl -fso /dev/null http://localhost:$${SHRIMPLY_SERVER_PORT}/
      interval: 10s
      timeout: 3s
      retries: 3
      start_period: 5m
```

Mulai kontainer:

```console
$ docker compose up -d
```

Model diunduh saat penggunaan pertama ke `.docker/huggingface` di sebelah
`compose.yaml`. Tempatkan bobot konversi suara lokal Pneuma (`.safetensors`
atau `.pth`) di `.docker/pneuma/models`.

### Image GPU dan CPU

- - CUDA 12.6 adalah image default (`tumbleweed`, atau `dev` untuk kanal Dev).
- CUDA 13.0 (untuk GPU NVIDIA Turing atau lebih baru dengan driver yang kompatibel):

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- Hapus `gpus: all` dari `compose.yaml`. Ucapan, OCR, segmentasi SAM 2, dan
  pelacakan kamera COLMAP berjalan di CPU; pembuatan video dan VGGT-SLAM
  memerlukan CUDA.

## Menghubungkan Shrimply

1. Buka **Pengaturan → Server → Server Inferensi** dan tambahkan
   `http://127.0.0.1:27487` (atau URL host jarak jauh).
2. Pilih perangkat aktif (`cuda:0`, `cpu`, dan sebagainya) di bawah **Komputasi**.

Compose menggunakan jaringan host dan server tidak memiliki autentikasi bawaan,
jadi batasi port `27487` hanya untuk klien tepercaya atau tempatkan di belakang
proksi terautentikasi.

## Beban kerja yang didukung

Lihat [AI Lokal](../editor/integrations/local-ai.md) untuk cara menggunakan
setiap alat di editor, dan
[Lisensi](../licenses.md#compute-server-and-model-weights) untuk ketentuan
AGPLv3 serta bobot model.

| Alat editor | Model | Perangkat |
| --- | --- | --- |
| Transkripsi (takarir ucapan-ke-teks) | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA atau CPU |
| Teks ke Ucapan dan Hasilkan Ucapan | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA atau CPU |
| Pengubah audio Ubah Suara | Pneuma (bobot lokal `.safetensors` / `.pth`) | CUDA atau CPU |
| Pemilihan Teks pada pratinjau dijeda (OCR) | PP-OCRv6-small | CUDA atau CPU |
| Pengubah raster Segment Anything 2 | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA atau CPU |
| Pelacakan Kamera 3D pada klip 3D | COLMAP (CUDA atau CPU), VGGT-SLAM (hanya CUDA) | CUDA atau CPU |
| Klip Pembuatan Video | MiniMax H3, Wan 2.1 / 2.2 | Hanya CUDA |
