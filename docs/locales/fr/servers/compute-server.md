# Serveur de calcul

Exécutez les modèles Shrimply de parole, d’OCR, de segmentation vidéo, de suivi
de caméra 3D et de génération vidéo sur une machine Linux x86-64 locale ou
distante. Dans l’interface de l’éditeur, les serveurs de calcul apparaissent
dans **Paramètres → Serveurs → Serveurs d’inférence**.

## Exécution avec Docker Compose

Sur Linux x86-64, installez Docker avec Compose. L’accélération GPU nécessite
NVIDIA Container Toolkit et
[Docker Compose 2.30.0 ou ultérieur](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Enregistrez [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
dans son propre répertoire :

```docker-compose
name: server

services:
  server:
    image: ghcr.io/soirihiroka/shrimply-compute:${SHRIMPLY_SERVER_TAG:-tumbleweed}
    gpus: all
    network_mode: host
    environment:
      SHRIMPLY_SERVER_PORT: ${SHRIMPLY_SERVER_PORT:-27487}
    volumes:
      - ./.docker/huggingface:/root/.cache/huggingface
      - ./.docker/pneuma/models:/app/models
    healthcheck:
      test: curl -fso /dev/null http://localhost:$${SHRIMPLY_SERVER_PORT}/
      interval: 10s
      timeout: 3s
      retries: 3
      start_period: 5m
```

Démarrez le conteneur :

```console
$ docker compose up -d
```

Les modèles se téléchargent lors de la première utilisation dans
`.docker/huggingface` à côté de `compose.yaml`. Placez les poids locaux de
conversion vocale Pneuma (`.safetensors` ou `.pth`) dans `.docker/pneuma/models`.

### Images GPU et CPU

- - CUDA 12.6 est l'image par défaut (`tumbleweed`, ou `dev` pour le canal Dev).
- CUDA 13.0 (pour les GPU NVIDIA Turing ou plus récents avec un pilote compatible) :

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- Supprimez `gpus: all` de `compose.yaml`. La parole, l’OCR, la segmentation
  SAM 2 et le suivi de caméra COLMAP fonctionnent sur CPU ; la génération vidéo
  et VGGT-SLAM nécessitent CUDA.

## Connecter Shrimply

1. Ouvrez **Paramètres → Serveurs → Serveurs d’inférence** et ajoutez
   `http://127.0.0.1:27487` (ou l’URL de l’hôte distant).
2. Sélectionnez le périphérique actif (`cuda:0`, `cpu`, etc.) sous **Calcul**.

Compose utilise le réseau de l’hôte et le serveur ne dispose d’aucune
authentification intégrée ; limitez donc le port `27487` aux clients de confiance
ou placez-le derrière un proxy authentifié.

## Charges de travail prises en charge

Consultez [IA locale](../editor/integrations/local-ai.md) pour savoir comment utiliser chaque
outil dans l’éditeur, et
[Licences](../licenses.md#compute-server-and-model-weights) pour les conditions
AGPLv3 et des poids de modèles.

| Outil de l’éditeur | Modèles | Périphérique |
| --- | --- | --- |
| Transcrire (sous-titres de reconnaissance vocale) | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA ou CPU |
| Synthèse vocale et Générer une voix | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA ou CPU |
| Modificateur audio Changement de voix | Pneuma (poids locaux `.safetensors` / `.pth`) | CUDA ou CPU |
| Sélection de texte dans l’aperçu en pause (OCR) | PP-OCRv6-small | CUDA ou CPU |
| Modificateur raster Segment Anything 2 | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA ou CPU |
| Suivi de caméra 3D sur les clips 3D | COLMAP (CUDA ou CPU), VGGT-SLAM (CUDA uniquement) | CUDA ou CPU |
| Clips de génération vidéo | MiniMax H3, Wan 2.1 / 2.2 | CUDA uniquement |
