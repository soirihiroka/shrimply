# Rozwój serwera projektów

## Uruchamianie ze źródeł

Wyeksportuj [dane uwierzytelniające serwera](install.md#run-with-docker) w swojej
powłoce i uruchom poniższe polecenie z katalogu głównego repozytorium.

```console
$ make dev-project-server
```

Serwer nasłuchuje na adresie `127.0.0.1:27486` (z wyłączonym wykrywaniem w sieci
LAN na interfejsie loopback) i przechowuje dane w
`target/project-server-dev.sqlite` oraz
`target/project-server-dev.sqlite.blobs/`. Dla projektów protokołu 6 użyj nowego
woluminu pamięci. Uruchom `make project-server-check`, aby uruchomić linter dla
serwera w języku Rust.

## Budowanie obrazu Docker

Zbuduj kontener z katalogu głównego repozytorium. Serwer korzysta z własnego
obszaru roboczego Cargo i pliku blokady w katalogu `project-server/`.

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Przekazanie zmiennej `SHRIMPLY_BUILD_GIT_HASH` wypełnia dane wyjściowe
`--build-info` oraz `GET /v1`, dzięki czemu zdalna obsługa techniczna może
zweryfikować przygotowaną kompilację. Użyj `shrimply-project:local` jako obrazu w
swoim [pliku Compose lub poleceniu Docker](install.md#run-with-docker).
