# Project Server Development

## Run from source

Export the [server credentials](install.md#run-with-docker) in your shell and run
this from the repository root.

```console
$ make dev-project-server
```

The server binds to `127.0.0.1:27486` (with LAN discovery disabled on loopback)
and stores data in `target/project-server-dev.sqlite` and
`target/project-server-dev.sqlite.blobs/`. Use a fresh storage volume for
protocol 6 projects. Run `make project-server-check` to lint the Rust server.

## Build the Docker image

Build the container from the repository root. The server uses its own Cargo
workspace and lockfile under `project-server/`.

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Passing `SHRIMPLY_BUILD_GIT_HASH` populates `--build-info` and `GET /v1` so
remote maintenance can verify the staged build. Use `shrimply-project:local` as
the image in your [Compose file or Docker command](install.md#run-with-docker).
