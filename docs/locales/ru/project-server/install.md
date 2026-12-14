# Установка сервера проектов

## Запуск в Docker

Создайте файл `project-server.env` с учётными данными (эта учётная запись получает доступ ко всем проектам на сервере):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Сохраните `compose.yaml` рядом с `project-server.env` и запустите его командой `docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:dev
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

Эта конфигурация привязывает сервер к `127.0.0.1:27486` для локального использования или работы за обратным прокси. Для прямого доступа по локальной сети с обнаружением через DNS-SD замените `ports` на `network_mode: host` и задайте `SHRIMPLY_PROJECT_SERVER_NAME`, чтобы Docker не передавал идентификатор контейнера.

## Хранилище

Сервер хранит `/data/projects.sqlite` (метаданные и встроенный текст) вместе с `/data/projects.sqlite.blobs/` (медиафайлы с адресацией по содержимому; путь формируется добавлением `.blobs` к пути базы данных).

Чтобы примонтировать каталоги хоста вместо именованного тома, сделайте их доступными для записи пользователю контейнера с UID/GID `10001` (например, `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) и примонтируйте в `/data` (при необходимости — второй диск в `/data/projects.sqlite.blobs`). Останавливайте сервер перед созданием резервных копий или совместным перемещением обоих путей.

## Конфигурация

### Переменные окружения

| Переменная | Обязательна | По умолчанию | Описание |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Да | — | Имя пользователя для входа (непустое, без символа `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Да | — | Пароль для входа (непустой). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | Нет | Имя хоста | Отображаемое имя для `GET /v1`, каталога и обнаружения в локальной сети (не более 80 символов). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | Нет | Вкл. (кроме loopback) | Задайте `0`, чтобы отключить объявление DNS-SD в локальной сети (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | Нет | Выкл. | Путь к Unix-сокету от `packaging/project-server-maintenance.py` для удалённого перезапуска и обновления. |
| `SHRIMPLY_BUILD_GIT_HASH` | Нет | — | 40-символьный SHA-хэш коммита, возвращаемый `GET /v1` и `--build-info` (необходим для удалённого обслуживания). |

### Аргументы CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- `LISTEN_ADDRESS` по умолчанию равен `0.0.0.0:27486`.
- `DATABASE_PATH` в Docker по умолчанию равен `/data/projects.sqlite`.
- `--version` и `--build-info` выводят сведения о версии и протоколе и завершают работу.

## Подключение из Shrimply

1. Добавьте URL сервера (например, `http://127.0.0.1:27486`) в разделе **Настройки → Серверы → Серверы проектов** и выполните вход (или используйте `shrimply project login`). Для имён хостов без указания схемы сначала выполняется попытка подключения по HTTPS, затем по HTTP на порт `27486`.
2. [Создайте или откройте общий проект](index.md#shared-projects) из окна запуска.

При работе за обратным прокси терминируйте HTTPS и проксируйте `GET /v1`, `/shrimply.project.v4.ProjectSignIn/*` и `/shrimply.project.v4.ProjectService/*` по открытому HTTP/2 (удаляя любой префикс пути в URL).

## Удалённый перезапуск и обновление

На хосте Linux с Docker Compose запустите менеджер обслуживания:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Примонтируйте `./project-server-maintenance:/maintenance` внутрь контейнера (не сам файл сокета), задайте `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` и при использовании обратного прокси перенаправляйте запросы к `/shrimply.project.maintenance.v1.ProjectMaintenance/*`.

| Параметр | По умолчанию | Описание |
| --- | --- | --- |
| `--compose-file` | Обязателен | Путь к файлу `compose.yaml`. |
| `--socket` | Обязателен | Путь на хосте для Unix-сокета. |
| `--service` | `shrimply-project-server` | Имя сервиса Compose. |
| `--server-uid` | `10001` | UID хоста, которому разрешено подключение к сокету. |
| `--pull` | Выкл. | Опрашивать реестр каждые 5 мин для обновлений (иначе проверяет локальный образ каждые 15 с для перезапусков). |
