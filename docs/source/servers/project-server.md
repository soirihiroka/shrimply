# Project Server

Host shared Shrimply projects, revision history, synced media, and live capture
sessions on a local or remote machine (default port `27486`).

## Run with Docker Compose

Create `project-server.env` with credentials (this account accesses all projects
on the server):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Save `compose.yaml` beside `project-server.env` and start the container with
`docker compose up -d`:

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

This binds to `127.0.0.1:27486` for local access or a reverse proxy. For direct
LAN access with automatic DNS-SD discovery, replace `ports` with
`network_mode: host` and set `SHRIMPLY_PROJECT_SERVER_NAME` so Docker does not
advertise the container ID.

## Connect Shrimply

1. Open **Settings → Servers → Project Servers**, add the server URL (such as
   `http://127.0.0.1:27486`), and sign in, or run `shrimply project login` from
   the [CLI](../editor/cli.md). Bare hostnames try HTTPS first, then HTTP on
   port `27486`.
2. Choose the server under **Location** when creating a new project, or open an
   existing shared project from the launcher.

Behind a reverse proxy, terminate HTTPS and forward `GET /v1`,
`/shrimply.project.v4.ProjectSignIn/*`, and
`/shrimply.project.v4.ProjectService/*` over cleartext HTTP/2, stripping any URL
path prefix.

## Shared projects and version history

Collaborators keep independent playheads and selections. Non-overlapping edits
merge onto the latest revision automatically; active editing requires a server
connection.

- Use **Save As** to export a standalone `.shrimp` file and
  its adjacent `.media` folder (move both together).
- [Blender](../editor/integrations/blender.md) and
  [Manim](../editor/integrations/manim.md) scenes are supported in local desktop
  projects only—they run external local tools and rely on local imports or
  external assets that are not bundled on the server. Render them to media files
  before adding them to a shared project.
- **Settings → Cache → Clear** removes locally downloaded media
  and pinned remote Ebi assets without affecting server storage.

### CLI version history

Upgrade Shrimply and the project server together. Address a shared project in
the CLI with `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Omit `--dry-run` to publish the restored revision as a new head
(`--expected-head` aborts if newer edits landed in the meantime).

### Embedded project text files

Projects can embed scripts and text data under case-sensitive paths:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Embedded Ebi scripts resolve relative imports inside the project file tree, and
remote HTTP assets fetched by a shared Ebi script are pinned on the server for
all collaborators.

## Storage, configuration, and upgrades

The container stores `/data/projects.sqlite` alongside
`/data/projects.sqlite.blobs/`. To bind-mount host directories instead of a
named volume, make them writable by UID/GID `10001` (for example,
`sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) and mount at
`/data`. Stop the server before backing up or moving both paths together.

### Environment variables and CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS` defaults to `0.0.0.0:27486`; `DATABASE_PATH` defaults to
`/data/projects.sqlite` in Docker (`--version` and `--build-info` print version
metadata and exit).

| Variable | Required | Default | Description |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Yes | None | Sign-in username (non-empty, no `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Yes | None | Sign-in password (non-empty). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | No | Hostname | Display name for catalog and LAN discovery (max 80 chars). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | No | On (non-loopback) | Set to `0` to disable LAN DNS-SD (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | No | Off | Unix socket path from `packaging/project-server-maintenance.py` for remote restart/upgrade. |
| `SHRIMPLY_BUILD_GIT_HASH` | No | None | 40-char commit SHA required for remote maintenance verification. |

### Remote restart and upgrade

On a Linux Docker Compose host, run the maintenance manager beside Compose:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Bind-mount `./project-server-maintenance:/maintenance` into the container (mount
the directory, not the socket file itself), set
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`, and
forward `/shrimply.project.maintenance.v1.ProjectMaintenance/*` if using a
reverse proxy.

| Option | Default | Description |
| --- | --- | --- |
| `--compose-file` | Required | Path to `compose.yaml`. |
| `--socket` | Required | Host path for the Unix socket. |
| `--service` | `shrimply-project-server` | Compose service name. |
| `--server-uid` | `10001` | Host UID allowed to connect to the socket. |
| `--pull` | Off | Poll registry every 5 min for upgrades (otherwise checks local image every 15 s for restarts). |
