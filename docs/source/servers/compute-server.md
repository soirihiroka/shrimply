# Compute Server

Run Shrimply's speech, OCR, video segmentation, 3D camera tracking, and video
generation models on a local or remote x86-64 Linux machine. In the editor UI,
compute servers appear under **Settings → Servers → Inference Servers**.

## Run with Docker Compose

On x86-64 Linux, install Docker with Compose. GPU acceleration requires the
NVIDIA Container Toolkit and
[Docker Compose 2.30.0 or later](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Save [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
in its own directory:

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

Start the container:

```console
$ docker compose up -d
```

Models download on first use into `.docker/huggingface` next to `compose.yaml`.
Place local Pneuma voice conversion weights (`.safetensors` or `.pth`) in
`.docker/pneuma/models`.

### GPU and CPU images

- CUDA 12.6 is the default image (`tumbleweed`, or `dev` for the Dev channel).
- CUDA 13.0 (for Turing or newer NVIDIA GPUs with a compatible driver):

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- Remove `gpus: all` from `compose.yaml`. Speech, OCR, SAM 2
  segmentation, and COLMAP camera tracking run on CPU; video generation and
  VGGT-SLAM require CUDA.

## Connect Shrimply

1. Open **Settings → Servers → Inference Servers** and add
   `http://127.0.0.1:27487` (or the remote host's URL).
2. Select the active device (`cuda:0`, `cpu`, and so on) under **Compute**.

Compose uses host networking and the server has no built-in
authentication, so restrict port `27487` to trusted clients or place it behind an
authenticated proxy.

## Supported workloads

See [Local AI](../editor/integrations/local-ai.md) for how to use
each tool in the editor, and
[Licenses](../licenses.md#compute-server-and-model-weights) for AGPLv3 and model
weight terms.

| Editor tool | Models | Device |
| --- | --- | --- |
| Transcribe (speech-to-text captions) | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA or CPU |
| Text to Speech and Generate Speech | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA or CPU |
| Voice Change audio modifier | Pneuma (local `.safetensors` / `.pth` weights) | CUDA or CPU |
| Text Selection in paused preview (OCR) | PP-OCRv6-small | CUDA or CPU |
| Segment Anything 2 raster modifier | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA or CPU |
| 3D Camera Tracking on 3D clips | COLMAP (CUDA or CPU), VGGT-SLAM (CUDA only) | CUDA or CPU |
| Video Generation clips | MiniMax H3, Wan 2.1 / 2.2 | CUDA only |
