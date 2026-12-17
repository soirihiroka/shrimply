# Сервер проектов

Размещайте общие проекты Shrimply, историю ревизий, синхронизированные
медиафайлы и сеансы захвата в реальном времени на локальной или удалённой
машине (порт по умолчанию `27486`).

## Запуск с помощью Docker Compose

Создайте файл `project-server.env` с учётными данными (эта учётная запись имеет
доступ ко всем проектам на сервере):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Сохраните `compose.yaml` рядом с `project-server.env` и запустите контейнер
командой `docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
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

Эта конфигурация привязывается к `127.0.0.1:27486` для локального доступа или
работы за обратным прокси. Для прямого доступа в локальной сети с
автоматическим обнаружением DNS-SD замените `ports` на `network_mode: host` и
задайте `SHRIMPLY_PROJECT_SERVER_NAME`, чтобы Docker не объявлял идентификатор
контейнера.

## Подключение Shrimply

1. Откройте **Настройки → Серверы → Серверы проектов**, добавьте URL сервера
   (например, `http://127.0.0.1:27486`) и выполните вход, либо выполните
   `shrimply project login` из [CLI](../editor/cli.md). Имена хостов без схемы
   сначала пробуют HTTPS, а затем HTTP на порту `27486`.
2. Выберите сервер в поле **Расположение** при создании нового проекта или
   откройте существующий общий проект из лаунчера.

За обратным прокси завершайте HTTPS и проксируйте `GET /v1`,
`/shrimply.project.v4.ProjectSignIn/*` и
`/shrimply.project.v4.ProjectService/*` по открытому HTTP/2, удаляя любой
префикс пути URL.

## Общие проекты и история версий

Участники сохраняют независимые курсоры воспроизведения и выделения.
Непересекающиеся правки автоматически объединяются поверх последней ревизии;
для активного редактирования требуется подключение к серверу.

- Используйте **Сохранить как**, чтобы экспортировать автономный файл `.shrimp`
  и соседнюю папку `.media` (перемещайте их вместе).
- Отдельно рендерите сцены [Blender](../editor/integrations/blender.md) и
  [Manim](../editor/integrations/manim.md) в медиафайлы перед добавлением в
  общий проект.
- **Настройки → Кэш → Очистить** удаляет локально загруженные медиафайлы и
  закреплённые удалённые ресурсы Ebi, не затрагивая хранилище сервера.

### История версий в CLI

Обновляйте Shrimply и сервер проектов одновременно. Указывайте общий проект в
CLI в формате `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Опустите `--dry-run`, чтобы опубликовать восстановленную ревизию как новую
вершину (`--expected-head` прервёт операцию, если тем временем появились более
новые правки).

### Встроенные текстовые файлы проекта

Проекты могут содержать встроенные скрипты и текстовые данные по путям с учётом
регистра:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Встроенные скрипты Ebi разрешают относительные импорты внутри дерева файлов
проекта, а удалённые HTTP-ресурсы, загружаемые общим скриптом Ebi, закрепляются
на сервере для всех участников.

## Хранилище, конфигурация и обновления

Контейнер хранит `/data/projects.sqlite` рядом с
`/data/projects.sqlite.blobs/`. Чтобы использовать bind-mount каталогов хоста
вместо именованного тома, выдайте права на запись для UID/GID `10001`
(например, `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) и
смонтируйте каталог в `/data`. Остановите сервер перед резервным копированием
или совместным переносом обоих путей.

### Переменные окружения и CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS` по умолчанию равен `0.0.0.0:27486`; `DATABASE_PATH` в Docker
по умолчанию равен `/data/projects.sqlite` (`--version` и `--build-info`
выводят метаданные версии и завершают работу).

| Переменная | Обязательна | По умолчанию | Описание |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Да | Нет | Имя пользователя для входа (не пустое, без `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Да | Нет | Пароль для входа (не пустой). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | Нет | Имя хоста | Отображаемое имя для каталога и обнаружения в локальной сети (макс. 80 символов). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | Нет | Вкл. (не loopback) | Установите `0`, чтобы отключить LAN DNS-SD (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | Нет | Выкл. | Путь к Unix-сокету от `packaging/project-server-maintenance.py` для удалённого перезапуска/обновления. |
| `SHRIMPLY_BUILD_GIT_HASH` | Нет | Нет | 40-символьный SHA коммита, необходимый для проверки удалённого обслуживания. |

### Удалённый перезапуск и обновление

На Linux-хосте с Docker Compose запустите менеджер обслуживания рядом с Compose:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Смонтируйте `./project-server-maintenance:/maintenance` в контейнер (монтируйте
каталог, а не сам файл сокета), задайте
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` и
проксируйте `/shrimply.project.maintenance.v1.ProjectMaintenance/*`, если
используется обратный прокси.

| Параметр | По умолчанию | Описание |
| --- | --- | --- |
| `--compose-file` | Обязателен | Путь к `compose.yaml`. |
| `--socket` | Обязателен | Путь на хосте для Unix-сокета. |
| `--service` | `shrimply-project-server` | Имя сервиса Compose. |
| `--server-uid` | `10001` | UID хоста, которому разрешено подключаться к сокету. |
| `--pull` | Выкл. | Опрашивает реестр каждые 5 мин для обновлений (иначе каждые 15 с проверяет локальный образ для перезапуска). |
