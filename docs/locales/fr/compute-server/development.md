# Développement du serveur de calcul

Nécessite Python 3.14 et `uv`. Depuis la racine du dépôt :

```console
$ make dev-compute-server
$ make compute-server-check
```

## Compiler l’image Docker

```console
$ docker build -t shrimply-compute:local compute-server
```

Passez `--build-arg CUDA_VERSION=13.0` pour la variante CUDA 13.0. Consultez [Fonctionnement](index.md) pour l’API HTTP/MessagePack.
