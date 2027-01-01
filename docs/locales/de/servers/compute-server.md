# Rechenserver

Führen Sie Shrimplys Modelle für Sprache, OCR, Videosegmentierung,
3D-Kameratracking und Videogenerierung auf einem lokalen oder entfernten
x86-64-Linux-Rechner aus. In der Editor-Oberfläche erscheinen Rechenserver
unter **Einstellungen → Server → Inferenzserver**.

## Mit Docker Compose ausführen

Installieren Sie unter x86-64-Linux Docker mit Compose. Für GPU-Beschleunigung
sind das NVIDIA Container Toolkit und
[Docker Compose 2.30.0 oder neuer](https://docs.docker.com/reference/compose-file/container-spec/#gpus)
erforderlich.

Speichern Sie [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
in einem eigenen Verzeichnis:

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

Starten Sie den Container:

```console
$ docker compose up -d
```

Modelle werden bei der ersten Verwendung in `.docker/huggingface` neben
`compose.yaml` heruntergeladen. Legen Sie lokale
Pneuma-Stimmkonvertierungsgewichte (`.safetensors` oder `.pth`) in
`.docker/pneuma/models` ab.

### GPU- und CPU-Images

- - CUDA 12.6 ist das Standard-Image (`tumbleweed`, oder `dev` für den Dev-Kanal).
- CUDA 13.0 (für NVIDIA-GPUs ab Turing mit kompatiblem Treiber):

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- Entfernen Sie `gpus: all` aus `compose.yaml`. Sprache, OCR, SAM-2-Segmentierung
  und COLMAP-Kameratracking laufen auf der CPU; Videogenerierung und VGGT-SLAM
  erfordern CUDA.

## Shrimply verbinden

1. Öffnen Sie **Einstellungen → Server → Inferenzserver** und fügen Sie
   `http://127.0.0.1:27487` (oder die URL des entfernten Hosts) hinzu.
2. Wählen Sie das aktive Gerät (`cuda:0`, `cpu` usw.) unter **Compute** aus.

Compose verwendet Host-Networking und der Server besitzt keine eingebaute
Authentifizierung; beschränken Sie Port `27487` daher auf vertrauenswürdige
Clients oder schalten Sie einen authentifizierten Proxy davor.

## Unterstützte Workloads

Siehe [Lokale KI](../editor/integrations/local-ai.md) zur Verwendung der einzelnen Werkzeuge
im Editor sowie [Lizenzen](../licenses.md#compute-server-and-model-weights) zu
den AGPLv3- und Modellgewicht-Bedingungen.

| Editor-Werkzeug | Modelle | Gerät |
| --- | --- | --- |
| Transkribieren (Sprache-zu-Text-Untertitel) | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA oder CPU |
| Text-zu-Sprache und Sprache generieren | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA oder CPU |
| Audio-Modifikator Stimmänderung | Pneuma (lokale `.safetensors`- / `.pth`-Gewichte) | CUDA oder CPU |
| Textauswahl in pausierter Vorschau (OCR) | PP-OCRv6-small | CUDA oder CPU |
| Raster-Modifikator Segment Anything 2 | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA oder CPU |
| 3D-Kameratracking auf 3D-Clips | COLMAP (CUDA oder CPU), VGGT-SLAM (nur CUDA) | CUDA oder CPU |
| Videogenerierungs-Clips | MiniMax H3, Wan 2.1 / 2.2 | Nur CUDA |
