# Установка сервера вычислений

Запускайте задачи инференса Shrimply — обработку речи, OCR, сегментацию, 3D-трекинг и генерацию видео — на локальной или удалённой машине под управлением Linux.

## Запуск с помощью Docker Compose

На x86-64 Linux установите Docker с поддержкой Compose. Для доступа к GPU требуются NVIDIA Container Toolkit и [Docker Compose версии 2.30.0 или новее](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Сохраните [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml) в отдельный каталог:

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

Запустите сервер:

```console
$ docker compose up -d
```

Модели загружаются при первом использовании. Compose хранит кэш Hugging Face в каталоге `.docker/huggingface` рядом с `compose.yaml`. Локальные модели преобразования голоса (`.safetensors` или `.pth`) размещаются в `.docker/pneuma/models`.

### GPU и CPU

По умолчанию Compose использует образ с **CUDA 12.6**. Для **CUDA 13.0** на видеокарте NVIDIA архитектуры Turing или новее с совместимым драйвером:

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

Для работы только на CPU удалите `gpus: all` из `compose.yaml`. Для генерации видео и трекинга камеры VGGT-SLAM требуется CUDA; обработка речи, OCR, сегментация и трекинг COLMAP могут выполняться на CPU.

## Подключение Shrimply

В разделе **Настройки → Серверы → Серверы инференса** добавьте `http://127.0.0.1:8787` или URL-адрес удалённого хоста, затем выберите устройство в разделе **Вычисления**.

Compose использует сеть хоста. Ограничьте доступ только доверенными клиентами, поскольку API вычислений не имеет встроенной аутентификации.

Подробнее о жизненном цикле запросов, возможностях и ограничениях см. в разделе [Принцип работы](index.md), а об условиях AGPL и лицензировании весов моделей — в разделе [Лицензии](licenses.md).
