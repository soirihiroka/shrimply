# Compute Server Development

Use Python 3.14 and uv. From the repository root, run the server from your checkout.

```console
$ make dev-compute-server
```

Run `make compute-server-check` for type checking.

## Build the Docker image

```console
$ docker build -t shrimply-compute:local compute-server
```

Add `--build-arg CUDA_VERSION=13.0` to build the CUDA 13.0 variant.

See the [compute server protocol](https://github.com/soirihiroka/shrimply/blob/main/compute-server/PROTOCOL.md) for the API.
