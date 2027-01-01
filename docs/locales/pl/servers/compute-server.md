# Serwer obliczeniowy

Uruchamiaj modele Shrimply do obsługi mowy, OCR, segmentacji wideo, śledzenia
kamery 3D oraz generowania wideo na lokalnej lub zdalnej maszynie Linux x86-64.
W interfejsie edytora serwery obliczeniowe znajdują się w
**Ustawienia → Serwery → Serwery inferencji**.

## Uruchamianie za pomocą Docker Compose

Na systemie Linux x86-64 zainstaluj Docker wraz z Compose. Akceleracja GPU
wymaga NVIDIA Container Toolkit oraz
[Docker Compose 2.30.0 lub nowszego](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Zapisz [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
w osobnym katalogu:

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

Uruchom kontener:

```console
$ docker compose up -d
```

Modele są pobierane przy pierwszym użyciu do `.docker/huggingface` obok
`compose.yaml`. Umieść lokalne wagi konwersji głosu Pneuma (`.safetensors` lub
`.pth`) w `.docker/pneuma/models`.

### Obrazy GPU i CPU

- - CUDA 12.6 to domyślny obraz (`tumbleweed`, lub `dev` dla kanału Dev).
- CUDA 13.0 (dla GPU NVIDIA z architektury Turing lub nowszej ze zgodnym sterownikiem):

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- Usuń `gpus: all` z `compose.yaml`. Mowa, OCR, segmentacja SAM 2 i śledzenie
  kamery COLMAP działają na CPU; generowanie wideo oraz VGGT-SLAM wymagają CUDA.

## Łączenie z Shrimply

1. Otwórz **Ustawienia → Serwery → Serwery inferencji** i dodaj
   `http://127.0.0.1:27487` (lub adres URL zdalnego hosta).
2. Wybierz aktywne urządzenie (`cuda:0`, `cpu` itd.) w sekcji **Obliczenia**.

Compose korzysta z sieci hosta, a serwer nie ma wbudowanego uwierzytelniania,
dlatego ogranicz dostęp do portu `27487` do zaufanych klientów lub umieść go za
uwierzytelnianym proxy.

## Obsługiwane zadania

Zobacz [Lokalna AI](../editor/integrations/local-ai.md), aby dowiedzieć się, jak
używać poszczególnych narzędzi w edytorze, oraz
[Licencje](../licenses.md#compute-server-and-model-weights), aby zapoznać się z
warunkami AGPLv3 i licencjami wag modeli.

| Narzędzie edytora | Modele | Urządzenie |
| --- | --- | --- |
| Transkrypcja (napisy mowa-tekst) | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA lub CPU |
| Zamiana tekstu na mowę i Generowanie mowy | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA lub CPU |
| Modyfikator audio Zmiana głosu | Pneuma (lokalne wagi `.safetensors` / `.pth`) | CUDA lub CPU |
| Zaznaczanie tekstu w wstrzymanym podglądzie (OCR) | PP-OCRv6-small | CUDA lub CPU |
| Modyfikator rastrowy Segment Anything 2 | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA lub CPU |
| Śledzenie kamery 3D na klipach 3D | COLMAP (CUDA lub CPU), VGGT-SLAM (tylko CUDA) | CUDA lub CPU |
| Klipy generowania wideo | MiniMax H3, Wan 2.1 / 2.2 | Tylko CUDA |
