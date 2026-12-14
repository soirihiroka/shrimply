# Come funziona

Il server di calcolo (`compute-server/src/main.py`) esegue i carichi di lavoro ML e di visione artificiale al di fuori del processo dell'editor tramite HTTP, utilizzando payload MessagePack ed eventi in streaming (`queued`, `progress`, `result`, `error`; protocollo 4.1).

## Endpoint

| Endpoint | Scopo | Dispositivo |
| --- | --- | --- |
| `GET /` | Stato del server, versione del protocollo, funzionalità, dispositivi Torch e carico | — |
| `GET /tts/models`, `/pneuma/models`, `/video-generation/models` | Cataloghi dei modelli disponibili | — |
| `PUT /compute/device?device=<id>` | Seleziona il dispositivo attivo (`cpu`, `cuda:0`, …) | — |
| `PUT /compute/jobs/{job_id}/heartbeat`, `DELETE /compute/jobs/{job_id}` | Keepalive e annullamento dei job (associati tramite l'header UUID `Shrimply-Job-ID`) | — |
| `POST /transcriptions` | Riconoscimento vocale (Parakeet, Qwen3 ASR, Whisper, Distil-Whisper); indici dei segmenti a 16 kHz | CUDA o CPU |
| `POST /speech` | Sintesi vocale (Qwen3 TTS, IndexTTS 2 / 2.5); restituisce WAV | CUDA o CPU |
| `POST /pneuma/conversions` | Conversione vocale (Pneuma, pesi locali `.safetensors`/`.pth`); restituisce WAV | CUDA o CPU |
| `POST /ocr` | Riconoscimento del testo in anteprima (`PP-OCRv6-small`) da un file PNG | CUDA o CPU |
| `POST /sam2/analyses` | Segmentazione video (SAM 2.1) da un archivio di fotogrammi | CUDA o CPU |
| `POST /3dtracking/analyses` | Tracciamento 3D della fotocamera (COLMAP, VGGT-SLAM) da un archivio di fotogrammi | COLMAP: CUDA/CPU; VGGT-SLAM: CUDA |
| `POST /video-generations` | Generazione video (MiniMax H3, Wan 2.1 / 2.2) | Solo CUDA |

## Formati multimediali e limiti

Gli endpoint audio accettano audio codificato (`{kind: "encoded", data: <bytes>}`, decodificato tramite PyAV/FFmpeg) o PCM float32 little-endian interleaved (`{kind: "pcm", data: <bytes>, sample_rate, channels}`). Le immagini utilizzano i decodificatori raster di Pillow (trasposte in RGB secondo i metadati EXIF; EPS, PDF, PSD e WMF vengono rifiutati).

- **Audio:** limite di 512 MiB decodificati; limite di caricamento di 512 MiB per la trascrizione; limite di caricamento di 64 MiB per TTS (riferimento massimo di 15 s) e conversione vocale.
- **OCR:** PNG fino a 64 MiB e 35.389.440 pixel.
- **Generazione video:** 256 MiB per elemento di riferimento, 512 MiB per i file multimediali combinati.
- **Archivi di fotogrammi:** archivio massimo di 8 GiB (SAM 2: fotogrammi 1024×1024, 16 MiB/fotogramma; tracciamento 3D: 64 MiB/fotogramma JPEG).

Consulta [Licenze](licenses.md) per i termini della licenza AGPL e dei pesi dei modelli.
