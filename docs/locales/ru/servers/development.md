# Разработка серверов

Запускайте или проверяйте оба сервера из корня репозитория через `Makefile`
либо собирайте локальные контейнерные образы с помощью Docker.

## Сервер проектов

### Запуск из исходного кода

Экспортируйте [учётные данные сервера](project-server.md#run-with-docker-compose)
в своей оболочке и выполните:

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server` привязывается к `127.0.0.1:27486` (с отключённым
обнаружением в локальной сети на loopback) и записывает данные в
`target/project-server-dev.sqlite` и `target/project-server-dev.sqlite.blobs/`.

### Сборка Docker-образа

У сервера проектов есть собственное рабочее пространство Cargo и файл блокировки
в каталоге `project-server/`. Выполняйте сборку из корня репозитория:

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Передача `SHRIMPLY_BUILD_GIT_HASH` заполняет `--build-info` и `GET /v1`, чтобы
[удалённое обслуживание](project-server.md#remote-restart-and-upgrade) могло
проверять подготовленные сборки.

## Сервер вычислений

### Запуск из исходного кода

Требуются Python 3.14 и `uv`. Из корня репозитория:

```console
$ make dev-compute-server
$ make compute-server-check
```

### Сборка Docker-образа

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

Передайте `--build-arg CUDA_VERSION=13.0` для варианта с CUDA 13.0.
