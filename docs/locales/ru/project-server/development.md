# Разработка сервера проектов

## Запуск из исходного кода

Экспортируйте [учётные данные сервера](install.md#run-with-docker) в своей оболочке и выполните следующую команду из корня репозитория.

```console
$ make dev-project-server
```

Сервер привязывается к адресу `127.0.0.1:27486` (с отключённым обнаружением в локальной сети на loopback-интерфейсе) и хранит данные в `target/project-server-dev.sqlite` и `target/project-server-dev.sqlite.blobs/`. Для проектов протокола 6 используйте новый том хранилища. Для проверки кода Rust-сервера линтером выполните `make project-server-check`.

## Сборка Docker-образа

Соберите контейнер из корня репозитория. Сервер использует собственное рабочее пространство Cargo и lock-файл в каталоге `project-server/`.

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Передача `SHRIMPLY_BUILD_GIT_HASH` заполняет данные для `--build-info` и `GET /v1`, чтобы удалённое обслуживание могло проверить подготовленную сборку. Укажите `shrimply-project:local` в качестве образа в вашем [файле Compose или команде Docker](install.md#run-with-docker).
