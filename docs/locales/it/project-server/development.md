# Sviluppo del server di progetto

## Esecuzione dai sorgenti

Esporta le [credenziali del server](install.md#run-with-docker) nella tua shell ed esegui
questo comando dalla directory radice del repository.

```console
$ make dev-project-server
```

Il server si associa a `127.0.0.1:27486` (con il rilevamento LAN disabilitato su loopback)
e archivia i dati in `target/project-server-dev.sqlite` e
`target/project-server-dev.sqlite.blobs/`. Usa un volume di archiviazione nuovo per
i progetti del protocollo 6. Esegui `make project-server-check` per eseguire il lint del server Rust.

## Compilazione dell'immagine Docker

Compila il container dalla directory radice del repository. Il server utilizza il proprio workspace Cargo
e lockfile sotto `project-server/`.

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Passando `SHRIMPLY_BUILD_GIT_HASH` si popolano `--build-info` e `GET /v1` in modo che
la manutenzione remota possa verificare la build preparata. Usa `shrimply-project:local` come
immagine nel tuo [file Compose o comando Docker](install.md#run-with-docker).
