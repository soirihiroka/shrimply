# Sviluppo del server di calcolo

Richiede Python 3.14 e `uv`. Dalla radice del repository:

```console
$ make dev-compute-server
$ make compute-server-check
```

## Creazione dell'immagine Docker

```console
$ docker build -t shrimply-compute:local compute-server
```

Passa `--build-arg CUDA_VERSION=13.0` per la variante CUDA 13.0. Consulta [Come funziona](index.md) per l'API HTTP/MessagePack.
