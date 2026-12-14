# Projektserver-Entwicklung

## Aus dem Quellcode starten

Exportiere die [Server-Zugangsdaten](install.md#run-with-docker) in deiner Shell
und führe diesen Befehl im Stammverzeichnis des Repositorys aus.

```console
$ make dev-project-server
```

Der Server bindet an `127.0.0.1:27486` (mit deaktivierter LAN-Erkennung auf
dem Loopback-Interface) und speichert Daten in `target/project-server-dev.sqlite`
sowie `target/project-server-dev.sqlite.blobs/`. Verwende für Projekte mit
Protokoll 6 ein frisches Speicher-Volume. Führe `make project-server-check` aus,
um den Rust-Server mit dem Linter zu prüfen.

## Docker-Image bauen

Baue den Container aus dem Stammverzeichnis des Repositorys. Der Server nutzt
einen eigenen Cargo-Workspace und eine eigene Lockdatei unter `project-server/`.

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Das Übergeben von `SHRIMPLY_BUILD_GIT_HASH` füllt `--build-info` und `GET /v1`,
sodass die Fernwartung den bereitgestellten Build verifizieren kann. Verwende
`shrimply-project:local` als Image in deiner
[Compose-Datei oder deinem Docker-Befehl](install.md#run-with-docker).
