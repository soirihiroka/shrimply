# Сервер вычислений

Запускайте модели Shrimply для речи, OCR, сегментации видео, 3D-трекинга камеры
и генерации видео на локальной или удалённой машине x86-64 Linux. В интерфейсе
редактора серверы вычислений отображаются в разделе
**Настройки → Серверы → Серверы инференса**.

## Запуск с помощью Docker Compose

На x86-64 Linux установите Docker с Compose. Для ускорения на GPU требуются
NVIDIA Container Toolkit и
[Docker Compose 2.30.0 или новее](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Сохраните [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
в отдельный каталог:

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

Запустите контейнер:

```console
$ docker compose up -d
```

Модели загружаются при первом использовании в `.docker/huggingface` рядом с
`compose.yaml`. Поместите локальные веса преобразования голоса Pneuma
(`.safetensors` или `.pth`) в `.docker/pneuma/models`.

### Образы GPU и CPU

- - Образ по умолчанию — CUDA 12.6 (`tumbleweed`, или `dev` для канала Dev).
- CUDA 13.0 (для GPU NVIDIA архитектуры Turing или новее с совместимым драйвером):

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- Удалите `gpus: all` из `compose.yaml`. Речь, OCR, сегментация SAM 2 и
  трекинг камеры COLMAP работают на CPU; для генерации видео и VGGT-SLAM
  требуется CUDA.

## Подключение Shrimply

1. Откройте **Настройки → Серверы → Серверы инференса** и добавьте
   `http://127.0.0.1:27487` (или URL удалённого хоста).
2. Выберите активное устройство (`cuda:0`, `cpu` и т. д.) в разделе **Вычисления**.

Compose использует сеть хоста, а встроенной аутентификации у сервера нет,
поэтому ограничьте доступ к порту `27487` доверенными клиентами или разместите
его за прокси с аутентификацией.

## Поддерживаемые задачи

См. [Локальный ИИ](../editor/integrations/local-ai.md) об использовании каждого
инструмента в редакторе и
[Лицензии](../licenses.md#compute-server-and-model-weights) об условиях AGPLv3
и весов моделей.

| Инструмент редактора | Модели | Устройство |
| --- | --- | --- |
| Транскрибация (субтитры из речи) | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA или CPU |
| Текст в речь и Генерация речи | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA или CPU |
| Аудиомодификатор Изменение голоса | Pneuma (локальные веса `.safetensors` / `.pth`) | CUDA или CPU |
| Выделение текста в приостановленном предпросмотре (OCR) | PP-OCRv6-small | CUDA или CPU |
| Растровый модификатор Segment Anything 2 | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA или CPU |
| 3D-трекинг камеры для 3D-клипов | COLMAP (CUDA или CPU), VGGT-SLAM (только CUDA) | CUDA или CPU |
| Клипы генерации видео | MiniMax H3, Wan 2.1 / 2.2 | Только CUDA |
