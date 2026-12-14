# Instalasi Server Komputasi

Jalankan beban kerja inferensi Shrimply—ucapan, OCR, segmentasi, pelacakan 3D, dan
pembuatan video—di mesin Linux lokal atau jarak jauh.

## Menjalankan dengan Docker Compose

Pada Linux x86-64, instal Docker beserta Compose. Akses GPU memerlukan NVIDIA
Container Toolkit dan [Docker Compose 2.30.0 atau yang lebih baru](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Simpan [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
di direktorinya sendiri:

```docker-compose
name: server

services:
  server:
    image: ghcr.io/soirihiroka/shrimply-compute:${SHRIMPLY_SERVER_TAG:-dev}
    gpus: all
    network_mode: host
    volumes:
      - ./.docker/huggingface:/root/.cache/huggingface
      - ./.docker/pneuma/models:/app/models
    healthcheck:
      test: curl -fso /dev/null http://localhost:8787/
      interval: 10s
      timeout: 3s
      retries: 3
      start_period: 5m
```

Jalankan server:

```console
$ docker compose up -d
```

Model akan diunduh pada penggunaan pertama. Compose menyimpan cache Hugging Face di
`.docker/huggingface` di sebelah `compose.yaml`. Model konversi suara lokal
(`.safetensors` atau `.pth`) berada di `.docker/pneuma/models`.

### GPU dan CPU

Compose menggunakan citra **CUDA 12.6** secara default. Untuk **CUDA 13.0** dengan
GPU NVIDIA Turing atau yang lebih baru dan driver yang kompatibel:

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

Untuk penggunaan CPU saja, hapus `gpus: all` dari `compose.yaml`. Pembuatan video
dan pelacakan kamera VGGT-SLAM memerlukan CUDA; ucapan, OCR, segmentasi, dan
pelacakan COLMAP dapat berjalan di CPU.

## Menghubungkan Shrimply

Di **Pengaturan → Server → Server Inferensi**, tambahkan `http://127.0.0.1:8787`
atau URL host jarak jauh, lalu pilih perangkat di bawah **Komputasi**.

Compose menggunakan jaringan host. Batasi akses hanya untuk klien tepercaya karena
API komputasi tidak memiliki autentikasi bawaan.

Lihat [Cara Kerja](index.md) untuk siklus hidup permintaan, kapabilitas, dan
batasannya, serta [Lisensi](licenses.md) untuk ketentuan AGPL dan bobot model.
