# Hesaplama Sunucusu

Shrimply’nin konuşma, OCR, video bölütleme, 3B kamera takibi ve video oluşturma
modellerini yerel veya uzak bir x86-64 Linux makinede çalıştırın. Düzenleyici
arayüzünde hesaplama sunucuları **Ayarlar → Sunucular → Çıkarım Sunucuları**
altında görünür.

## Docker Compose ile çalıştırma

x86-64 Linux üzerinde Compose ile birlikte Docker’ı kurun. GPU hızlandırma için
NVIDIA Container Toolkit ve
[Docker Compose 2.30.0 veya üzeri](https://docs.docker.com/reference/compose-file/container-spec/#gpus)
gerekir.

[`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
dosyasını kendi dizinine kaydedin:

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

Kapsayıcıyı başlatın:

```console
$ docker compose up -d
```

Modeller ilk kullanımda `compose.yaml` dosyasının yanındaki `.docker/huggingface`
dizinine indirilir. Yerel Pneuma ses dönüştürme ağırlıklarını (`.safetensors`
veya `.pth`) `.docker/pneuma/models` içine yerleştirin.

### GPU ve CPU görüntüleri

- - CUDA 12.6 varsayılan imajdır (`tumbleweed` veya Dev kanalı için `dev`).
- CUDA 13.0 (uyumlu sürücülü Turing veya daha yeni NVIDIA GPU’lar için):

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- `compose.yaml` dosyasından `gpus: all` satırını kaldırın. Konuşma, OCR, SAM 2
  bölütleme ve COLMAP kamera takibi CPU üzerinde çalışır; video oluşturma ve
  VGGT-SLAM için CUDA gerekir.

## Shrimply'yi bağlama

1. **Ayarlar → Sunucular → Çıkarım Sunucuları** bölümünü açın ve
   `http://127.0.0.1:27487` (veya uzak ana makinenin URL’sini) ekleyin.
2. **Hesaplama** altından etkin aygıtı (`cuda:0`, `cpu` vb.) seçin.

Compose ana makine ağını kullanır ve sunucuda yerleşik kimlik doğrulama yoktur;
bu nedenle `27487` bağlantı noktasını güvenilir istemcilerle sınırlandırın veya
kimlik doğrulamalı bir vekil sunucunun arkasına yerleştirin.

## Desteklenen iş yükleri

Düzenleyicide her aracın nasıl kullanılacağını öğrenmek için
[Yerel Yapay Zekâ](../editor/integrations/local-ai.md), AGPLv3 ve model ağırlık
koşulları için [Lisanslar](../licenses.md#compute-server-and-model-weights)
sayfalarına bakın.

| Düzenleyici aracı | Modeller | Aygıt |
| --- | --- | --- |
| Yazıya Dök (konuşmadan metne altyazılar) | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA veya CPU |
| Metinden Konuşmaya ve Konuşma Oluştur | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA veya CPU |
| Ses Değiştirme ses değiştiricisi | Pneuma (yerel `.safetensors` / `.pth` ağırlıkları) | CUDA veya CPU |
| Duraklatılmış önizlemede Metin Seçimi (OCR) | PP-OCRv6-small | CUDA veya CPU |
| Segment Anything 2 piksel değiştiricisi | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA veya CPU |
| 3B kliplerde 3B Kamera Takibi | COLMAP (CUDA veya CPU), VGGT-SLAM (yalnızca CUDA) | CUDA veya CPU |
| Video Oluşturma klipleri | MiniMax H3, Wan 2.1 / 2.2 | Yalnızca CUDA |
