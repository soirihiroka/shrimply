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

## Connect from Shrimply

1. In **Settings → Servers → Project Servers**, add the server URL and
   sign in. For the local setup above, use `http://127.0.0.1:27486`.
2. [Create or open a shared project](index.md) from the launcher.

For remote access, terminate HTTPS at an HTTP/2 reverse proxy. Forward
`/shrimply.project.v4.ProjectSignIn/*` and
`/shrimply.project.v4.ProjectService/*` over cleartext HTTP/2 to the server.
Also forward `GET /v1` for the version check. If the public URL has a path
prefix, strip it before forwarding.
