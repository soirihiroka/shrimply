# Servidor de cómputo

Ejecuta los modelos de Shrimply para voz, OCR, segmentación de vídeo,
seguimiento de cámara 3D y generación de vídeo en un equipo Linux x86-64 local o
remoto. En la interfaz del editor, los servidores de cómputo aparecen en
**Configuración → Servidores → Servidores de inferencia**.

## Ejecutar con Docker Compose

En Linux x86-64, instala Docker con Compose. La aceleración por GPU requiere
NVIDIA Container Toolkit y
[Docker Compose 2.30.0 o posterior](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Guarda [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
en su propio directorio:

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

Inicia el contenedor:

```console
$ docker compose up -d
```

Los modelos se descargan la primera vez que se utilizan en `.docker/huggingface`
junto a `compose.yaml`. Coloca los pesos locales de conversión de voz de Pneuma
(`.safetensors` o `.pth`) en `.docker/pneuma/models`.

### Imágenes de GPU y CPU

- - CUDA 12.6 es la imagen predeterminada (`tumbleweed`, o `dev` para el canal Dev).
- CUDA 13.0 (para GPU NVIDIA Turing o posteriores con un controlador compatible):

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- Elimina `gpus: all` de `compose.yaml`. Voz, OCR, segmentación SAM 2 y
  seguimiento de cámara COLMAP funcionan en CPU; la generación de vídeo y
  VGGT-SLAM requieren CUDA.

## Conectar Shrimply

1. Abre **Configuración → Servidores → Servidores de inferencia** y añade
   `http://127.0.0.1:27487` (o la URL del host remoto).
2. Selecciona el dispositivo activo (`cuda:0`, `cpu`, etc.) en **Cómputo**.

Compose utiliza red del host y el servidor no incluye autenticación integrada,
así que restringe el puerto `27487` a clientes de confianza o colócalo detrás de
un proxy autenticado.

## Cargas de trabajo compatibles

Consulta [IA local](../editor/integrations/local-ai.md) para ver cómo usar cada herramienta
en el editor y [Licencias](../licenses.md#compute-server-and-model-weights) para
los términos de AGPLv3 y de los pesos de los modelos.

| Herramienta del editor | Modelos | Dispositivo |
| --- | --- | --- |
| Transcribir (subtítulos de voz a texto) | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA o CPU |
| Texto a voz y Generar voz | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA o CPU |
| Modificador de audio Cambio de voz | Pneuma (pesos locales `.safetensors` / `.pth`) | CUDA o CPU |
| Selección de texto en vista previa pausada (OCR) | PP-OCRv6-small | CUDA o CPU |
| Modificador ráster Segment Anything 2 | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA o CPU |
| Seguimiento de cámara 3D en clips 3D | COLMAP (CUDA o CPU), VGGT-SLAM (solo CUDA) | CUDA o CPU |
| Clips de generación de vídeo | MiniMax H3, Wan 2.1 / 2.2 | Solo CUDA |
