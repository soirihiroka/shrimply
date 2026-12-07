# Project Server Installation

## Run with Docker

Create `project-server.env` with a username and password. This account has
access to all projects on the server.

```text
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

```console
$ docker run -d --name shrimply-project-server --restart unless-stopped \
    --env-file project-server.env \
    -p 127.0.0.1:27486:27486 \
    -v shrimply-projects:/data \
    ghcr.io/soirihiroka/shrimply-project:dev
```

The `shrimply-projects` volume holds the database and media. Stop the
container before backing up or moving the volume.
Use a fresh volume when setting up protocol 6 with the shared blob store.

## Connect from Shrimply

1. In **Settings → Servers → Project Servers**, add the server URL and
   sign in. For the local setup above, use `http://127.0.0.1:27486`.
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

Mount the manager directory into the project server container and set
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`.
The Docker image runs as UID 10001. For a different UID or a user-namespace
mapping, pass the UID that the host sees to the manager's `--server-uid` option.
If using a reverse proxy, forward
`/shrimply.project.maintenance.v1.ProjectMaintenance/*` to the same HTTP/2
upstream as the project service.

Once this is enabled, signed-in clients can request maintenance. Shrimply
offers the action in the version dialog when the staged build's release
and protocol match the client. The server refuses to restart during an
active recording. The client waits for the staged revision to respond before
reopening the project.
