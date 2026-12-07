# Project Server Development

## Run from source

Export the [server credentials](install.md#run-with-docker) in your shell and run
this from the repository root.

```console
$ make dev-project-server
```

The server binds to `127.0.0.1:27486` and stores data in
`target/project-server-dev.sqlite` and its adjacent `.blobs` directory. Use a fresh storage volume for protocol 6 projects.
Run `make project-server-check` to lint the Rust server.

## Build the Docker image

From the repository root, build the container from your checkout.

```console
$ docker buildx build --load -f Dockerfile.project-server -t shrimply-project:local .
```

Use `shrimply-project:local` as the image in the [installation command](install.md#run-with-docker).
