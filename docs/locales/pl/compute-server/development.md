# Rozwój serwera obliczeniowego

Wymaga Pythona 3.14 oraz `uv`. Z katalogu głównego repozytorium:

```console
$ make dev-compute-server
$ make compute-server-check
```

## Budowanie obrazu Docker

```console
$ docker build -t shrimply-compute:local compute-server
```

Przekaż `--build-arg CUDA_VERSION=13.0`, aby uzyskać wariant z CUDA 13.0. Zobacz [Jak to działa](index.md), aby poznać szczegóły API HTTP/MessagePack.
