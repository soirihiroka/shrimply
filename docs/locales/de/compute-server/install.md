# Compute-Server-Installation

Führe die Inferenz-Workloads von Shrimply – Sprache, OCR, Segmentierung, 3D-Tracking und Videogenerierung – auf einem lokalen oder entfernten Linux-Rechner aus.

## Mit Docker Compose ausführen

Installiere auf x86-64-Linux Docker mit Compose. Der GPU-Zugriff erfordert das NVIDIA Container Toolkit und [Docker Compose 2.30.0 oder neuer](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Speichere [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml) in einem eigenen Verzeichnis:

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

Starte den Server:

```console
$ docker compose up -d
```

Modelle werden bei der ersten Verwendung heruntergeladen. Compose speichert den Hugging-Face-Cache in `.docker/huggingface` neben `compose.yaml`. Lokale Modelle zur Stimmkonvertierung (`.safetensors` oder `.pth`) befinden sich in `.docker/pneuma/models`.

### GPU und CPU

Compose verwendet standardmäßig das **CUDA 12.6**-Image. Für **CUDA 13.0** mit einer NVIDIA-GPU ab Turing und einem kompatiblen Treiber:

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

Entferne für den reinen CPU-Betrieb `gpus: all` aus `compose.yaml`. Videogenerierung und VGGT-SLAM-Kameratracking erfordern CUDA; Sprache, OCR, Segmentierung und COLMAP-Tracking können auf der CPU laufen.

## Shrimply verbinden

Füge unter **Einstellungen → Server → Inferenzserver** `http://127.0.0.1:8787` oder die URL des entfernten Hosts hinzu und wähle dann unter **Compute** ein Gerät aus.

Compose verwendet Host-Networking. Beschränke den Zugriff auf vertrauenswürdige Clients, da die Compute-API über keine integrierte Authentifizierung verfügt.

Siehe [Funktionsweise](index.md) für den Anfrage-Lebenszyklus, Fähigkeiten und Limits sowie [Lizenzen](licenses.md) für die AGPL- und Modellgewichtsbedingungen.
