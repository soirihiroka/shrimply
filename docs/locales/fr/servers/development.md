# Développement des serveurs

Exécutez ou vérifiez l’un ou l’autre serveur depuis la racine du dépôt via le
`Makefile`, ou construisez des images de conteneur locales avec Docker.

## Serveur de projets

### Exécution depuis les sources

Exportez les [identifiants du serveur](project-server.md#run-with-docker-compose)
dans votre shell et exécutez :

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server` écoute sur `127.0.0.1:27486` (avec la découverte LAN
désactivée sur loopback) et écrit les données dans
`target/project-server-dev.sqlite` et `target/project-server-dev.sqlite.blobs/`.

### Compiler l’image Docker

Le serveur de projets possède son propre workspace Cargo et son propre fichier
de verrouillage dans `project-server/`. Compilez depuis la racine du dépôt :

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Passer `SHRIMPLY_BUILD_GIT_HASH` renseigne `--build-info` et `GET /v1` afin que
la [maintenance à distance](project-server.md#remote-restart-and-upgrade) puisse
vérifier les builds préparés.

## Serveur de calcul

### Exécution depuis les sources

Nécessite Python 3.14 et `uv`. Depuis la racine du dépôt :

```console
$ make dev-compute-server
$ make compute-server-check
```

### Compiler l’image Docker

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

Passez `--build-arg CUDA_VERSION=13.0` pour la variante CUDA 13.0.
