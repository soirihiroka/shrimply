# Compute Server Installation

Run Shrimply's inference workloads—speech, OCR, segmentation, 3D tracking, and
video generation—on a local or remote Linux machine.

## Run with Docker Compose

On x86-64 Linux, install Docker with Compose. GPU access requires the NVIDIA
Container Toolkit and [Docker Compose 2.30.0 or later](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Save [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
in its own directory:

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

Start the server:

```console
$ docker compose up -d
```

Models download on first use. Compose keeps the Hugging Face cache in
`.docker/huggingface` next to `compose.yaml`. Local voice conversion models
(`.safetensors` or `.pth`) live in `.docker/pneuma/models`.

### GPU and CPU

Compose uses the **CUDA 12.6** image by default. For **CUDA 13.0** with a
Turing or newer NVIDIA GPU and a compatible driver:

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

For CPU-only use, remove `gpus: all` from `compose.yaml`. Video generation
and VGGT-SLAM camera tracking require CUDA; speech, OCR, segmentation, and
COLMAP tracking can run on CPU.

## Connect Shrimply

In **Settings → Servers → Inference Servers**, add `http://127.0.0.1:8787`
or the remote host's URL, then select a device under **Compute**.

Compose uses host networking. Restrict access to trusted clients because the
compute API has no built-in authentication.

See [How It Works](index.md) for the request lifecycle, capabilities, and
limits, and [Licenses](licenses.md) for AGPL and model weight terms.
