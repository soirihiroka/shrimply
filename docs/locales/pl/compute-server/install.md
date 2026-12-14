# Instalacja serwera obliczeniowego

Uruchamiaj zadania inferencji Shrimply — mowę, OCR, segmentację, śledzenie 3D oraz
generowanie wideo — na lokalnej lub zdalnej maszynie z systemem Linux.

## Uruchamianie za pomocą Docker Compose

Na systemie Linux x86-64 zainstaluj Docker wraz z Compose. Dostęp do GPU wymaga
zestawu NVIDIA Container Toolkit oraz [Docker Compose 2.30.0 lub nowszego](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Zapisz plik [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
w osobnym katalogu:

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

Uruchom serwer:

```console
$ docker compose up -d
```

Modele są pobierane przy pierwszym użyciu. Compose przechowuje pamięć podręczną
Hugging Face w katalogu `.docker/huggingface` obok pliku `compose.yaml`. Lokalne
modele konwersji głosu (`.safetensors` lub `.pth`) znajdują się w katalogu
`.docker/pneuma/models`.

### GPU i CPU

Domyślnie Compose używa obrazu **CUDA 12.6**. Dla wersji **CUDA 13.0** na GPU
NVIDIA z architektury Turing lub nowszej oraz zgodnym sterownikiem:

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

Aby korzystać wyłącznie z CPU, usuń `gpus: all` z pliku `compose.yaml`. Generowanie
wideo oraz śledzenie kamery VGGT-SLAM wymagają CUDA; mowa, OCR, segmentacja oraz
śledzenie COLMAP mogą działać na CPU.

## Łączenie z Shrimply

W **Ustawienia → Serwery → Serwery inferencji** dodaj `http://127.0.0.1:8787`
lub adres URL zdalnego hosta, a następnie wybierz urządzenie w sekcji **Obliczenia**.

Compose używa trybu sieciowego hosta. Ogranicz dostęp wyłącznie do zaufanych
klientów, ponieważ API obliczeniowe nie ma wbudowanego uwierzytelniania.

Zobacz [Jak to działa](index.md), aby poznać cykl życia żądań, możliwości oraz
limity, a także [Licencje](licenses.md), aby zapoznać się z warunkami licencji
AGPL i wag modeli.
