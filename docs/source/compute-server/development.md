# Compute Server Development

Requires Python 3.14 and `uv`. From the repository root:

```console
$ make dev-compute-server
$ make compute-server-check
```

## Build the Docker image

```console
$ docker build -t shrimply-compute:local compute-server
```

Pass `--build-arg CUDA_VERSION=13.0` for the CUDA 13.0 variant. See [How It Works](index.md) for the HTTP/MessagePack API.
