# Fonctionnement

Le serveur de calcul (`compute-server/src/main.py`) exécute les charges de travail d’apprentissage automatique et de vision par ordinateur hors du processus de l’éditeur via HTTP, à l’aide de charges utiles MessagePack et d’événements diffusés en flux (`queued`, `progress`, `result`, `error` ; protocole 4.1).

## Points de terminaison

| Point de terminaison | Rôle | Périphérique |
| --- | --- | --- |
| `GET /` | État du serveur, version du protocole, capacités, périphériques Torch et charge | — |
| `GET /tts/models`, `/pneuma/models`, `/video-generation/models` | Catalogues des modèles disponibles | — |
| `PUT /compute/device?device=<id>` | Sélectionner le périphérique actif (`cpu`, `cuda:0`, …) | — |
| `PUT /compute/jobs/{job_id}/heartbeat`, `DELETE /compute/jobs/{job_id}` | Maintien en vie et annulation de tâche (associés via l’en-tête UUID `Shrimply-Job-ID`) | — |
| `POST /transcriptions` | Reconnaissance vocale (Parakeet, Qwen3 ASR, Whisper, Distil-Whisper) ; indices de segments à 16 kHz | CUDA ou CPU |
| `POST /speech` | Synthèse vocale (Qwen3 TTS, IndexTTS 2 / 2.5) ; renvoie un fichier WAV | CUDA ou CPU |
| `POST /pneuma/conversions` | Conversion vocale (Pneuma, poids locaux `.safetensors`/`.pth`) ; renvoie un fichier WAV | CUDA ou CPU |
| `POST /ocr` | Reconnaissance de texte sur aperçu (`PP-OCRv6-small`) à partir d’un fichier PNG | CUDA ou CPU |
| `POST /sam2/analyses` | Segmentation vidéo (SAM 2.1) à partir d’une archive d’images | CUDA ou CPU |
| `POST /3dtracking/analyses` | Suivi de caméra 3D (COLMAP, VGGT-SLAM) à partir d’une archive d’images | COLMAP : CUDA/CPU ; VGGT-SLAM : CUDA |
| `POST /video-generations` | Génération vidéo (MiniMax H3, Wan 2.1 / 2.2) | CUDA uniquement |

## Formats de médias et limites

Les points de terminaison audio acceptent l’audio encodé (`{kind: "encoded", data: <bytes>}`, décodé via PyAV/FFmpeg) ou le PCM float32 petit-boutiste entrelacé (`{kind: "pcm", data: <bytes>, sample_rate, channels}`). Les images utilisent les décodeurs matriciels de Pillow (transposées selon EXIF vers RGB ; EPS, PDF, PSD et WMF sont rejetés).

- **Audio :** limite de 512 Mio décodés ; limite d’envoi de 512 Mio pour la transcription ; limite d’envoi de 64 Mio pour la synthèse vocale (référence de 15 s max.) et la conversion vocale.
- **OCR :** PNG jusqu’à 64 Mio et 35 389 440 pixels.
- **Génération vidéo :** 256 Mio par élément de référence, 512 Mio au total pour les médias combinés.
- **Archives d’images :** archive de 8 Gio max. (SAM 2 : images de 1024×1024, 16 Mio/image ; suivi 3D : 64 Mio/image JPEG).

Consultez [Licences](licenses.md) pour les conditions de l’AGPL et des poids de modèles.
