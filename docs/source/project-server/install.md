# Project Server Installation

## Run with Docker

Create `project-server.env` with credentials (this account accesses all projects on the server):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Save `compose.yaml` beside `project-server.env` and start it with `docker compose up -d`:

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

This binds to `127.0.0.1:27486` for local use or a reverse proxy. For direct LAN access with DNS-SD discovery, replace `ports` with `network_mode: host` and set `SHRIMPLY_PROJECT_SERVER_NAME` so Docker does not report the container ID.

## Storage

The server stores `/data/projects.sqlite` (metadata and embedded text) alongside `/data/projects.sqlite.blobs/` (content-addressed media, derived by appending `.blobs` to the database path).

To bind-mount host directories instead of a named volume, make them writable by the container UID/GID `10001` (e.g. `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) and mount at `/data` (and optionally a second disk at `/data/projects.sqlite.blobs`). Stop the server before backing up or moving both paths together.

## Configuration

### Environment variables

| Variable | Required | Default | Description |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Yes | — | Sign-in username (non-empty, no `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Yes | — | Sign-in password (non-empty). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | No | Hostname | Display name for `GET /v1`, catalog, and LAN discovery (max 80 chars). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | No | On (non-loopback) | Set to `0` to disable LAN DNS-SD (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | No | Off | Unix socket path from `packaging/project-server-maintenance.py` for remote restart/upgrade. |
| `SHRIMPLY_BUILD_GIT_HASH` | No | — | 40-char commit SHA reported by `GET /v1` and `--build-info` (required for remote maintenance). |

### CLI arguments

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- `LISTEN_ADDRESS` defaults to `0.0.0.0:27486`.
- `DATABASE_PATH` defaults to `/data/projects.sqlite` in Docker.
- `--version` and `--build-info` print version/protocol metadata and exit.

## Connect from Shrimply

1. Add the server URL (e.g. `http://127.0.0.1:27486`) in **Settings → Servers → Project Servers** and sign in (or use `shrimply project login`). Bare hostnames try HTTPS first, then HTTP on port `27486`.
2. [Create or open a shared project](index.md#shared-projects) from the launcher.

Behind a reverse proxy, terminate HTTPS and forward `GET /v1`, `/shrimply.project.v4.ProjectSignIn/*`, and `/shrimply.project.v4.ProjectService/*` over cleartext HTTP/2 (stripping any URL path prefix).

## Remote restart and upgrade

On a Linux Docker Compose host, run the maintenance manager:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Bind-mount `./project-server-maintenance:/maintenance` into the container (not the socket file itself), set `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`, and forward `/shrimply.project.maintenance.v1.ProjectMaintenance/*` if using a reverse proxy.

| Option | Default | Description |
| --- | --- | --- |
| `--compose-file` | Required | Path to `compose.yaml`. |
| `--socket` | Required | Host path for the Unix socket. |
| `--service` | `shrimply-project-server` | Compose service name. |
| `--server-uid` | `10001` | Host UID allowed to connect to the socket. |
| `--pull` | Off | Poll registry every 5 min for upgrades (otherwise checks local image every 15 s for restarts). |
