# Server-Entwicklung

Starten oder prüfen Sie beide Server über das `Makefile` im Repository-Stamm
oder bauen Sie lokale Container-Images mit Docker.

## Projektserver

### Aus dem Quellcode starten

Exportieren Sie die [Server-Zugangsdaten](project-server.md#run-with-docker-compose)
in Ihrer Shell und führen Sie Folgendes aus:

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server` bindet an `127.0.0.1:27486` (mit deaktivierter
LAN-Erkennung auf Loopback) und schreibt Daten nach
`target/project-server-dev.sqlite` sowie
`target/project-server-dev.sqlite.blobs/`.

### Docker-Image bauen

Der Projektserver besitzt einen eigenen Cargo-Workspace und eine eigene
Lockfile unter `project-server/`. Bauen Sie vom Repository-Stamm aus:

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Durch die Übergabe von `SHRIMPLY_BUILD_GIT_HASH` werden `--build-info` und
`GET /v1` befüllt, sodass die
[Fernwartung](project-server.md#remote-restart-and-upgrade) bereitgestellte
Builds verifizieren kann.

## Rechenserver

### Aus dem Quellcode starten

Erfordert Python 3.14 und `uv`. Vom Repository-Stamm aus:

```console
$ make dev-compute-server
$ make compute-server-check
```

### Docker-Image bauen

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

Übergeben Sie `--build-arg CUDA_VERSION=13.0` für die CUDA-13.0-Variante.
