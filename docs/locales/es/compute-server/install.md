# Instalación del servidor de cómputo

Ejecuta las cargas de trabajo de inferencia de Shrimply —voz, OCR, segmentación, rastreo 3D y generación de vídeo— en una máquina Linux local o remota.

## Ejecutar con Docker Compose

En Linux x86-64, instala Docker con Compose. El acceso a la GPU requiere NVIDIA Container Toolkit y [Docker Compose 2.30.0 o posterior](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Guarda [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml) en su propio directorio:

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

Inicia el servidor:

```console
$ docker compose up -d
```

Los modelos se descargan en el primer uso. Compose guarda la caché de Hugging Face en `.docker/huggingface` junto a `compose.yaml`. Los modelos locales de conversión de voz (`.safetensors` o `.pth`) se encuentran en `.docker/pneuma/models`.

### GPU y CPU

Compose utiliza la imagen de **CUDA 12.6** de forma predeterminada. Para **CUDA 13.0** con una GPU NVIDIA Turing o posterior y un controlador compatible:

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

Para usarlo solo en CPU, elimina `gpus: all` de `compose.yaml`. La generación de vídeo y el rastreo de cámara VGGT-SLAM requieren CUDA; voz, OCR, segmentación y el rastreo COLMAP pueden ejecutarse en CPU.

## Conectar Shrimply

En **Ajustes → Servidores → Servidores de inferencia**, añade `http://127.0.0.1:8787` o la URL del host remoto y, a continuación, selecciona un dispositivo en **Cómputo**.

Compose utiliza la red del host. Restringe el acceso a clientes de confianza, ya que la API de cómputo no tiene autenticación integrada.

Consulta [Cómo funciona](index.md) para ver el ciclo de vida de las solicitudes, las capacidades y los límites, y [Licencias](licenses.md) para conocer los términos de la licencia AGPL y de los pesos de los modelos.
