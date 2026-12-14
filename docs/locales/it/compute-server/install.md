# Installazione del server di calcolo

Esegui i carichi di lavoro di inferenza di Shrimply — voce, OCR, segmentazione,
tracciamento 3D e generazione video — su una macchina Linux locale o remota.

## Esecuzione con Docker Compose

Su Linux x86-64, installa Docker con Compose. L'accesso alla GPU richiede
NVIDIA Container Toolkit e [Docker Compose 2.30.0 o successivo](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Salva [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
in una directory dedicata:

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

Avvia il server:

```console
$ docker compose up -d
```

I modelli vengono scaricati al primo utilizzo. Compose conserva la cache di
Hugging Face in `.docker/huggingface` accanto a `compose.yaml`. I modelli
locali di conversione vocale (`.safetensors` o `.pth`) risiedono in
`.docker/pneuma/models`.

### GPU e CPU

Compose utilizza per impostazione predefinita l'immagine **CUDA 12.6**. Per
**CUDA 13.0** con una GPU NVIDIA Turing o più recente e un driver compatibile:

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

Per l'uso con sola CPU, rimuovi `gpus: all` da `compose.yaml`. La generazione
video e il tracciamento della fotocamera VGGT-SLAM richiedono CUDA; voce, OCR,
segmentazione e tracciamento COLMAP possono essere eseguiti su CPU.

## Connessione a Shrimply

In **Impostazioni → Server → Server di inferenza**, aggiungi `http://127.0.0.1:8787`
o l'URL dell'host remoto, quindi seleziona un dispositivo sotto **Calcolo**.

Compose utilizza il networking host. Limita l'accesso ai client attendibili
perché l'API di calcolo non dispone di autenticazione integrata.

Consulta [Come funziona](index.md) per il ciclo di vita delle richieste, le
funzionalità e i limiti, e [Licenze](licenses.md) per i termini della licenza
AGPL e dei pesi dei modelli.
