# Разработка сервера вычислений

Требуются Python 3.14 и `uv`. Из корневого каталога репозитория выполните:

```console
$ make dev-compute-server
$ make compute-server-check
```

## Сборка образа Docker

```console
$ docker build -t shrimply-compute:local compute-server
```

Для варианта с CUDA 13.0 передайте `--build-arg CUDA_VERSION=13.0`. Описание HTTP/MessagePack API см. в разделе [Принцип работы](index.md).
