# Hesaplama Sunucusu Kurulumu

Shrimply'nin çıkarım iş yüklerini (konuşma, OCR, bölümleme, 3B takip ve video
oluşturma) yerel veya uzak bir Linux makinede çalıştırın.

## Docker Compose ile çalıştırma

x86-64 Linux'ta Docker'ı Compose ile birlikte kurun. GPU erişimi için NVIDIA
Container Toolkit ve [Docker Compose 2.30.0 veya üzeri](https://docs.docker.com/reference/compose-file/container-spec/#gpus) gerekir.

[`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml) dosyasını
kendi dizinine kaydedin:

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

Sunucuyu başlatın:

```console
$ docker compose up -d
```

Modeller ilk kullanımda indirilir. Compose, Hugging Face önbelleğini
`compose.yaml` dosyasının yanındaki `.docker/huggingface` dizininde tutar. Yerel
ses dönüştürme modelleri (`.safetensors` veya `.pth`) `.docker/pneuma/models`
dizininde bulunur.

### GPU ve CPU

Compose varsayılan olarak **CUDA 12.6** görüntüsünü kullanır. Turing veya daha
yeni bir NVIDIA GPU ve uyumlu bir sürücü ile **CUDA 13.0** için:

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

Yalnızca CPU kullanımı için `compose.yaml` dosyasından `gpus: all` satırını
kaldırın. Video oluşturma ve VGGT-SLAM kamera takibi CUDA gerektirir; konuşma,
OCR, bölümleme ve COLMAP takibi CPU üzerinde çalışabilir.

## Shrimply'yi bağlama

**Ayarlar → Sunucular → Çıkarım Sunucuları** bölümünde `http://127.0.0.1:8787`
adresini veya uzak ana bilgisayarın URL'sini ekleyin, ardından **Hesaplama**
altından bir aygıt seçin.

Compose ana bilgisayar ağını (host networking) kullanır. Hesaplama API'sinde
yerleşik kimlik doğrulama bulunmadığından erişimi güvenilir istemcilerle
sınırlandırın.

İstek yaşam döngüsü, yetenekler ve sınırlar için [Nasıl Çalışır](index.md)
sayfasına; AGPL ve model ağırlığı koşulları için [Lisanslar](licenses.md)
sayfasına bakın.
