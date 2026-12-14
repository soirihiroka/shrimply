# Développement du serveur de projets

## Exécution depuis les sources

Exportez les [identifiants du serveur](install.md#run-with-docker) dans votre shell
et exécutez cette commande depuis la racine du dépôt.

```console
$ make dev-project-server
```

Le serveur écoute sur `127.0.0.1:27486` (avec la découverte réseau local
désactivée sur l’interface de bouclage) et stocke les données dans
`target/project-server-dev.sqlite` et
`target/project-server-dev.sqlite.blobs/`. Utilisez un volume de stockage vierge
pour les projets du protocole 6. Exécutez `make project-server-check` pour
analyser le code du serveur Rust.

## Compiler l’image Docker

Compilez le conteneur depuis la racine du dépôt. Le serveur utilise son propre
espace de travail Cargo et son propre fichier de verrouillage dans
`project-server/`.

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

Fournir `SHRIMPLY_BUILD_GIT_HASH` renseigne `--build-info` et `GET /v1` afin que
la maintenance à distance puisse vérifier la version préparée. Utilisez
`shrimply-project:local` comme image dans votre
[fichier Compose ou commande Docker](install.md#run-with-docker).
