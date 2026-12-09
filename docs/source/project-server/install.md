# Project Server Installation

## Run with Docker

Create `project-server.env` with a username and password. This account has
access to all projects on the server.

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

### Docker Compose

Save `compose.yaml` next to `project-server.env`:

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

Start the server:

```console
$ docker compose up -d
```

### Docker CLI

```console
$ docker run -d --name shrimply-project-server --restart unless-stopped \
    --env-file project-server.env \
    -p 127.0.0.1:27486:27486 \
    -v shrimply-projects:/data \
    ghcr.io/soirihiroka/shrimply-project:dev
```

Both examples bind to `127.0.0.1:27486` for local use or a reverse proxy on the
same host. For direct LAN access with automatic DNS-SD discovery, replace
`ports` with `network_mode: host` (or `--network host` with `docker run`).
Set `SHRIMPLY_PROJECT_SERVER_NAME` in `project-server.env` so Docker does not
report the container ID as the server name.

## Configuration

### Environment variables

| Variable | Required | Default | Description |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Yes | — | Account username for sign-in. Must be non-empty and must not contain `:`. Has access to all projects on the server. |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Yes | — | Account password for sign-in. Must be non-empty. |
| `SHRIMPLY_PROJECT_SERVER_NAME` | No | System hostname (`Shrimply Project Server` for DNS-SD if unset) | Display name reported by `GET /v1`, the project catalog, and LAN discovery. Trimmed, control characters removed, max 80 characters. |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | No | Enabled on non-loopback addresses | Set to `0` to disable LAN DNS-SD (`_shrimply._tcp.local.`) advertisement. Automatically disabled when listening on a loopback address. |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | No | Disabled | Path to the Unix domain socket exposed by `packaging/project-server-maintenance.py` to enable remote restart and upgrade (Unix only). |
| `SHRIMPLY_BUILD_GIT_HASH` | No | — | Full 40-character Git commit SHA reported by `GET /v1` and `--build-info`. Set automatically in published Docker images and required for remote maintenance verification. |

### Command-line arguments

When running `shrimply-project-server` directly (or overriding `command` in
Docker):

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

| Argument | Required | Default | Description |
| --- | --- | --- | --- |
| `LISTEN_ADDRESS` | No | `0.0.0.0:27486` | `IP:PORT` socket address to bind. Pass before `DATABASE_PATH` to override the default address or port. |
| `DATABASE_PATH` | Yes | `/data/projects.sqlite` (in Docker) | Path to the SQLite database file. Media blobs are stored beside it in `<DATABASE_PATH>.blobs/`. |
| `--version` | No | — | Print `shrimply-project-server <version>` and exit. |
| `--build-info` | No | — | Print `<protocol>\t<version>\t<git_hash>` and exit. |

## Choose a storage location

The Docker setups above store both paths in the `shrimply-projects` volume.

- `/data/projects.sqlite` is the SQLite database. It holds project data and
  media metadata.
- `/data/projects.sqlite.blobs/` holds uploaded media as files.

To store both on a specific disk or storage pool, choose a directory on that
filesystem and bind-mount it at `/data`. The Docker image runs as UID and GID
10001. On a Linux host using the default Docker user mapping, create a writable
directory like this.

```console
$ sudo install -d -o 10001 -g 10001 /srv/shrimply-projects
```

In `compose.yaml`, replace `shrimply-projects:/data` with
`/srv/shrimply-projects:/data` (and remove the unused `volumes:` block at the
bottom). With `docker run`, replace `-v shrimply-projects:/data` with
`--mount type=bind,source=/srv/shrimply-projects,target=/data`.

The server derives the blob directory by appending `.blobs` to the full database
path. To put media on a separate disk in Docker, create a writable directory on
that disk and add a second mount such as
`/mnt/media/shrimply-blobs:/data/projects.sqlite.blobs` in `compose.yaml` or
`--mount type=bind,source=/mnt/media/shrimply-blobs,target=/data/projects.sqlite.blobs`
with `docker run`.

When running the binary directly, pass the database path as the last argument,
for example `shrimply-project-server /srv/shrimply-projects/projects.sqlite`.

Stop the server before backing up or moving storage. When moving an existing
protocol 6 installation, copy the database and blob directory to their new
locations before restarting. Include both in backups even if they are on
separate mounts. Use fresh storage when migrating from an older protocol to
protocol 6.

## Connect from Shrimply

1. In **Settings → Servers → Project Servers**, add the server URL and
   sign in. For the local setup above, use `http://127.0.0.1:27486`. Bare host
   names or IP addresses try HTTPS first and fall back to HTTP on port `27486`.
   You can also sign in from the CLI with `shrimply project login`.
2. [Create or open a shared project](index.md#shared-projects) from the launcher.

For remote access, terminate HTTPS at an HTTP/2 reverse proxy. Forward
`/shrimply.project.v4.ProjectSignIn/*` and
`/shrimply.project.v4.ProjectService/*` over cleartext HTTP/2 to the server.
Also forward `GET /v1` for the version check. If the public URL has a path
prefix, strip it before forwarding.

## Remote restart and upgrade

On a Linux Docker Compose host, run the deployment manager as a user who can
manage the project server's Compose service. The manager stages the image
declared in Compose and verifies its build metadata. Use `--pull` to also
stage newer images from the registry. Staging can take a few minutes on
the first run.

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Mount the manager directory (not the socket file itself, since the manager
recreates it on startup) into the project server container and set
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` in
`project-server.env`:

```docker-compose
    volumes:
      - shrimply-projects:/data
      - ./project-server-maintenance:/maintenance
```

| Manager option | Required | Default | Description |
| --- | --- | --- | --- |
| `--compose-file` | Yes | — | Path to the Docker Compose file (`compose.yaml`). |
| `--socket` | Yes | — | Host path where the Unix domain socket is created. |
| `--service` | No | `shrimply-project-server` | Compose service name declaring the project server image. |
| `--server-uid` | No | `10001` | Host UID allowed to connect to the socket (in addition to the manager's own UID). Adjust for a different UID or user-namespace mapping. |
| `--pull` | No | Off | Pull newer images from the registry every 5 minutes and offer upgrades; otherwise check the local image every 15 seconds and offer restarts. |

If using a reverse proxy, also forward
`/shrimply.project.maintenance.v1.ProjectMaintenance/*` to the same HTTP/2
upstream as the project service.

Once this is enabled, signed-in clients can request maintenance. Shrimply
offers the action in the version dialog when the staged build's release
and protocol match the client. The server refuses to restart during an
active recording. The client waits for the staged revision to respond before
reopening the project.
