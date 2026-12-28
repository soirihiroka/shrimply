# Rozwój serwerów

Uruchamiaj lub sprawdzaj oba serwery z katalogu głównego repozytorium poprzez
`Makefile`, albo buduj lokalne obrazy kontenerów za pomocą Docker.

## Serwer projektów

### Uruchamianie ze źródeł

Wyeksportuj [dane logowania serwera](project-server.md#run-with-docker-compose)
w swojej powłoce i uruchom:

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server` nasłuchuje na `127.0.0.1:27486` (z wyłączonym
wykrywaniem LAN na interfejsie loopback) i zapisuje dane w
`target/project-server-dev.sqlite` oraz `target/project-server-dev.sqlite.blobs/`.

### Budowanie obrazu Docker

Serwer projektów ma własną przestrzeń roboczą Cargo i plik lock w katalogu
`project-server/`. Buduj z katalogu głównego repozytorium:

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Przekazanie `SHRIMPLY_BUILD_GIT_HASH` wypełnia `--build-info` oraz `GET /v1`,
dzięki czemu [zdalna konserwacja](project-server.md#remote-restart-and-upgrade)
może weryfikować przygotowane kompilacje.

## Serwer obliczeniowy

### Uruchamianie ze źródeł

Wymaga Pythona 3.14 oraz `uv`. Z katalogu głównego repozytorium:

```console
$ make dev-compute-server
$ make compute-server-check
```

### Budowanie obrazu Docker

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

Przekaż `--build-arg CUDA_VERSION=13.0` dla wariantu CUDA 13.0.
