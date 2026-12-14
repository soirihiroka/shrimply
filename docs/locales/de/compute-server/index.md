# Funktionsweise

Der Compute-Server (`compute-server/src/main.py`) führt ML- und Vision-Workloads außerhalb des Editor-Prozesses über HTTP mit MessagePack-Payloads und gestreamten Ereignissen aus (`queued`, `progress`, `result`, `error`; Protokoll 4.1).

## Endpunkte

| Endpunkt | Zweck | Gerät |
| --- | --- | --- |
| `GET /` | Serverstatus, Protokollversion, Fähigkeiten, Torch-Geräte und Auslastung | — |
| `GET /tts/models`, `/pneuma/models`, `/video-generation/models` | Verfügbare Modellkataloge | — |
| `PUT /compute/device?device=<id>` | Aktives Gerät auswählen (`cpu`, `cuda:0`, …) | — |
| `PUT /compute/jobs/{job_id}/heartbeat`, `DELETE /compute/jobs/{job_id}` | Job-Keepalive und -Abbruch (Zuordnung über den UUID-Header `Shrimply-Job-ID`) | — |
| `POST /transcriptions` | Sprache-zu-Text (Parakeet, Qwen3 ASR, Whisper, Distil-Whisper); 16-kHz-Segmentindizes | CUDA oder CPU |
| `POST /speech` | Text-zu-Sprache (Qwen3 TTS, IndexTTS 2 / 2.5); gibt WAV zurück | CUDA oder CPU |
| `POST /pneuma/conversions` | Stimmkonvertierung (Pneuma, lokale `.safetensors`/`.pth`-Gewichte); gibt WAV zurück | CUDA oder CPU |
| `POST /ocr` | Vorschau-Texterkennung (`PP-OCRv6-small`) aus einem PNG | CUDA oder CPU |
| `POST /sam2/analyses` | Videosegmentierung (SAM 2.1) aus einem Frame-Archiv | CUDA oder CPU |
| `POST /3dtracking/analyses` | 3D-Kameratracking (COLMAP, VGGT-SLAM) aus einem Frame-Archiv | COLMAP: CUDA/CPU; VGGT-SLAM: CUDA |
| `POST /video-generations` | Videogenerierung (MiniMax H3, Wan 2.1 / 2.2) | Nur CUDA |

## Medienformate und Limits

Audio-Endpunkte akzeptieren kodiertes Audio (`{kind: "encoded", data: <bytes>}`, dekodiert über PyAV/FFmpeg) oder verschachteltes Little-Endian-float32-PCM (`{kind: "pcm", data: <bytes>, sample_rate, channels}`). Bilder verwenden Pillow-Rasterdecoder (EXIF-transponiert nach RGB; EPS, PDF, PSD und WMF werden abgelehnt).

- **Audio:** 512 MiB Dekodierungslimit; 512 MiB Upload-Limit für Transkription; 64 MiB Upload-Limit für TTS (max. 15 s Referenz) und Stimmkonvertierung.
- **OCR:** PNG bis zu 64 MiB und 35.389.440 Pixel.
- **Videogenerierung:** 256 MiB pro Referenzelement, 512 MiB kombinierte Medien.
- **Frame-Archive:** Max. 8 GiB pro Archiv (SAM 2: 1024×1024-Frames, 16 MiB/Frame; 3D-Tracking: 64 MiB/JPEG-Frame).

Siehe [Lizenzen](licenses.md) für die AGPL- und Modellgewichtsbedingungen.
