# Server Development

Run or lint either server from the repository root through the `Makefile`, or
build local container images with Docker.

## Project Server

### Run from source

Export the [server credentials](project-server.md#run-with-docker-compose) in
your shell and run:

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server` binds to `127.0.0.1:27486` (with LAN discovery
disabled on loopback) and writes data to `target/project-server-dev.sqlite` and
`target/project-server-dev.sqlite.blobs/`.

### Build the Docker image

The project server has its own Cargo workspace and lockfile under
`project-server/`. Build from the repository root:

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Passing `SHRIMPLY_BUILD_GIT_HASH` populates `--build-info` and `GET /v1` so
[remote maintenance](project-server.md#remote-restart-and-upgrade) can verify
staged builds.

## Compute Server

### Run from source

Requires Python 3.14 and `uv`. From the repository root:

```console
$ make dev-compute-server
$ make compute-server-check
```

### Build the Docker image

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

Pass `--build-arg CUDA_VERSION=13.0` for the CUDA 13.0 variant.
