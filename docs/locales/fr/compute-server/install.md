# Installation du serveur de calcul

Exécutez les charges d’inférence de Shrimply — voix, OCR, segmentation, suivi 3D et
génération vidéo — sur une machine Linux locale ou distante.

## Exécution avec Docker Compose

Sur Linux x86-64, installez Docker avec Compose. L’accès au GPU nécessite NVIDIA
Container Toolkit et [Docker Compose 2.30.0 ou version ultérieure](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Enregistrez [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
dans son propre répertoire :

```docker-compose
name: server

services:
  server:
    image: ghcr.io/soirihiroka/shrimply-compute:${SHRIMPLY_SERVER_TAG:-dev}
    gpus: all
    network_mode: host
    volumes:
      - ./.docker/huggingface:/root/.cache/huggingface
      - ./.docker/pneuma/models:/app/models
    healthcheck:
      test: curl -fso /dev/null http://localhost:8787/
      interval: 10s
      timeout: 3s
      retries: 3
      start_period: 5m
```

Démarrez le serveur :

```console
$ docker compose up -d
```

Les modèles sont téléchargés lors de la première utilisation. Compose conserve le cache
Hugging Face dans `.docker/huggingface` à côté de `compose.yaml`. Les modèles locaux de
conversion vocale (`.safetensors` ou `.pth`) se trouvent dans `.docker/pneuma/models`.

### GPU et CPU

Compose utilise l’image **CUDA 12.6** par défaut. Pour **CUDA 13.0** avec un
GPU NVIDIA Turing ou plus récent et un pilote compatible :

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

Pour une utilisation sur CPU uniquement, supprimez `gpus: all` de `compose.yaml`. La génération
vidéo et le suivi de caméra VGGT-SLAM nécessitent CUDA ; la voix, l’OCR, la segmentation et
le suivi COLMAP peuvent s’exécuter sur CPU.

## Connecter Shrimply

Dans **Paramètres → Serveurs → Serveurs d’inférence**, ajoutez `http://127.0.0.1:8787`
ou l’URL de l’hôte distant, puis sélectionnez un périphérique sous **Calcul**.

Compose utilise le réseau de l’hôte. Restreignez l’accès aux clients de confiance, car
l’API de calcul ne dispose d’aucune authentification intégrée.

Consultez [Fonctionnement](index.md) pour le cycle de vie des requêtes, les capacités et les
limites, ainsi que [Licences](licenses.md) pour les conditions de l’AGPL et des poids de modèles.
