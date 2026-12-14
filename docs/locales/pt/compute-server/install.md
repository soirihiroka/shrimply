# Instalação do servidor de computação

Execute as cargas de trabalho de inferência do Shrimply — fala, OCR, segmentação, rastreamento 3D e geração de vídeo — em uma máquina Linux local ou remota.

## Executar com Docker Compose

No Linux x86-64, instale o Docker com Compose. O acesso à GPU requer o NVIDIA Container Toolkit e o [Docker Compose 2.30.0 ou posterior](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Salve [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml) em seu próprio diretório:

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

Inicie o servidor:

```console
$ docker compose up -d
```

Os modelos são baixados no primeiro uso. O Compose mantém o cache do Hugging Face em `.docker/huggingface` ao lado de `compose.yaml`. Os modelos locais de conversão de voz (`.safetensors` ou `.pth`) ficam em `.docker/pneuma/models`.

### GPU e CPU

O Compose usa a imagem **CUDA 12.6** por padrão. Para **CUDA 13.0** com uma GPU NVIDIA Turing ou mais recente e um driver compatível:

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

Para uso exclusivo em CPU, remova `gpus: all` de `compose.yaml`. A geração de vídeo e o rastreamento de câmera VGGT-SLAM exigem CUDA; fala, OCR, segmentação e rastreamento COLMAP podem ser executados na CPU.

## Conectar o Shrimply

Em **Configurações → Servidores → Servidores de inferência**, adicione `http://127.0.0.1:8787` ou a URL do host remoto e, em seguida, selecione um dispositivo em **Computação**.

O Compose usa rede do host. Restrinja o acesso a clientes confiáveis porque a API de computação não possui autenticação integrada.

Consulte [Como funciona](index.md) para o ciclo de vida da solicitação, capacidades e limites, e [Licenças](licenses.md) para os termos da AGPL e dos pesos de modelos.
