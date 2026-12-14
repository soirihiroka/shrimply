# Cómo funciona

El servidor de cómputo (`compute-server/src/main.py`) ejecuta cargas de trabajo de aprendizaje automático y visión artificial fuera del proceso del editor sobre HTTP utilizando cargas útiles de MessagePack y eventos en flujo continuo (`queued`, `progress`, `result`, `error`; protocolo 4.1).

## Endpoints

| Endpoint | Propósito | Dispositivo |
| --- | --- | --- |
| `GET /` | Estado del servidor, versión del protocolo, capacidades, dispositivos Torch y carga | — |
| `GET /tts/models`, `/pneuma/models`, `/video-generation/models` | Catálogos de modelos disponibles | — |
| `PUT /compute/device?device=<id>` | Seleccionar el dispositivo activo (`cpu`, `cuda:0`, …) | — |
| `PUT /compute/jobs/{job_id}/heartbeat`, `DELETE /compute/jobs/{job_id}` | Mantenimiento de actividad y cancelación de trabajos (emparejados por la cabecera UUID `Shrimply-Job-ID`) | — |
| `POST /transcriptions` | Voz a texto (Parakeet, Qwen3 ASR, Whisper, Distil-Whisper); índices de segmentos a 16 kHz | CUDA o CPU |
| `POST /speech` | Texto a voz (Qwen3 TTS, IndexTTS 2 / 2.5); devuelve WAV | CUDA o CPU |
| `POST /pneuma/conversions` | Conversión de voz (Pneuma, pesos locales `.safetensors`/`.pth`); devuelve WAV | CUDA o CPU |
| `POST /ocr` | Reconocimiento de texto de vista previa (`PP-OCRv6-small`) a partir de un PNG | CUDA o CPU |
| `POST /sam2/analyses` | Segmentación de vídeo (SAM 2.1) a partir de un archivo de fotogramas | CUDA o CPU |
| `POST /3dtracking/analyses` | Rastreo de cámara 3D (COLMAP, VGGT-SLAM) a partir de un archivo de fotogramas | COLMAP: CUDA/CPU; VGGT-SLAM: CUDA |
| `POST /video-generations` | Generación de vídeo (MiniMax H3, Wan 2.1 / 2.2) | Solo CUDA |

## Formatos multimedia y límites

Los endpoints de audio aceptan audio codificado (`{kind: "encoded", data: <bytes>}`, decodificado mediante PyAV/FFmpeg) o PCM float32 little-endian entrelazado (`{kind: "pcm", data: <bytes>, sample_rate, channels}`). Las imágenes utilizan decodificadores ráster de Pillow (con transposición EXIF a RGB; se rechazan EPS, PDF, PSD y WMF).

- **Audio:** límite de 512 MiB decodificado; límite de subida de 512 MiB para transcripción; límite de subida de 64 MiB para TTS (máximo 15 s de referencia) y conversión de voz.
- **OCR:** PNG de hasta 64 MiB y 35 389 440 píxeles.
- **Generación de vídeo:** 256 MiB por elemento de referencia, 512 MiB de contenido multimedia combinado.
- **Archivos de fotogramas:** archivo de 8 GiB como máximo (SAM 2: fotogramas de 1024×1024, 16 MiB/fotograma; rastreo 3D: 64 MiB/fotograma JPEG).

Consulta [Licencias](licenses.md) para conocer los términos de la licencia AGPL y de los pesos de los modelos.
