# Sviluppo dei server

Esegui o analizza uno dei due server dalla radice del repository tramite il
`Makefile`, oppure compila immagini container locali con Docker.

## Server di progetti

### Esecuzione dai sorgenti

Esporta le [credenziali del server](project-server.md#run-with-docker-compose)
nella shell ed esegui:

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server` si mette in ascolto su `127.0.0.1:27486` (con il
rilevamento LAN disattivato su loopback) e scrive i dati in
`target/project-server-dev.sqlite` e `target/project-server-dev.sqlite.blobs/`.

### Compilazione dell’immagine Docker

Il server di progetti ha un proprio workspace Cargo e lockfile in
`project-server/`. Compila dalla radice del repository:

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Passare `SHRIMPLY_BUILD_GIT_HASH` popola `--build-info` e `GET /v1` così che la
[manutenzione remota](project-server.md#remote-restart-and-upgrade) possa
verificare le build preparate.

## Server di calcolo

### Esecuzione dai sorgenti

Richiede Python 3.14 e `uv`. Dalla radice del repository:

```console
$ make dev-compute-server
$ make compute-server-check
```

### Compilazione dell’immagine Docker

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

Passa `--build-arg CUDA_VERSION=13.0` per la variante CUDA 13.0.
