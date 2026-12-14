# Compute-Server-Entwicklung

Erfordert Python 3.14 und `uv`. Aus dem Stammverzeichnis des Repositorys:

```console
$ make dev-compute-server
$ make compute-server-check
```

## Docker-Image erstellen

```console
$ docker build -t shrimply-compute:local compute-server
```

Übergib `--build-arg CUDA_VERSION=13.0` für die CUDA-13.0-Variante. Siehe [Funktionsweise](index.md) für die HTTP-/MessagePack-API.
