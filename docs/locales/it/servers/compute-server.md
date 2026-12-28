# Server di calcolo

Esegui i modelli Shrimply per voce, OCR, segmentazione video, tracciamento
telecamera 3D e generazione video su una macchina Linux x86-64 locale o remota.
Nell’interfaccia dell’editor, i server di calcolo compaiono in
**Impostazioni → Server → Server d’inferenza**.

## Esecuzione con Docker Compose

Su Linux x86-64, installa Docker con Compose. L’accelerazione GPU richiede
NVIDIA Container Toolkit e
[Docker Compose 2.30.0 o successivo](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Salva [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
in una propria directory:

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

Avvia il container:

```console
$ docker compose up -d
```

I modelli vengono scaricati al primo utilizzo in `.docker/huggingface` accanto
a `compose.yaml`. Inserisci i pesi locali per la conversione vocale Pneuma
(`.safetensors` o `.pth`) in `.docker/pneuma/models`.

### Immagini GPU e CPU

- - CUDA 12.6 è l'immagine predefinita (`tumbleweed`, oppure `dev` per il canale Dev).
- CUDA 13.0 (per GPU NVIDIA Turing o più recenti con un driver compatibile):

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- Rimuovi `gpus: all` da `compose.yaml`. Voce, OCR, segmentazione SAM 2 e
  tracciamento telecamera COLMAP funzionano su CPU; generazione video e
  VGGT-SLAM richiedono CUDA.

## Connessione a Shrimply

1. Apri **Impostazioni → Server → Server d’inferenza** e aggiungi
   `http://127.0.0.1:27487` (o l’URL dell’host remoto).
2. Seleziona il dispositivo attivo (`cuda:0`, `cpu` e così via) sotto **Calcolo**.

Compose utilizza la rete dell’host e il server non dispone di autenticazione
integrata, quindi limita la porta `27487` ai client attendibili o posizionalo
dietro un proxy autenticato.

## Carichi di lavoro supportati

Consulta [IA locale](../editor/integrations/local-ai.md) per sapere come usare
ciascuno strumento nell’editor e
[Licenze](../licenses.md#compute-server-and-model-weights) per i termini AGPLv3
e dei pesi dei modelli.

| Strumento dell’editor | Modelli | Dispositivo |
| --- | --- | --- |
| Trascrivi (sottotitoli voce-testo) | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA o CPU |
| Sintesi vocale e Genera voce | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA o CPU |
| Modificatore audio Cambio voce | Pneuma (pesi locali `.safetensors` / `.pth`) | CUDA o CPU |
| Selezione testo nell’anteprima in pausa (OCR) | PP-OCRv6-small | CUDA o CPU |
| Modificatore raster Segment Anything 2 | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA o CPU |
| Tracciamento telecamera 3D su clip 3D | COLMAP (CUDA o CPU), VGGT-SLAM (solo CUDA) | CUDA o CPU |
| Clip di generazione video | MiniMax H3, Wan 2.1 / 2.2 | Solo CUDA |
