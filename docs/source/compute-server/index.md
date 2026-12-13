# How It Works

The compute server (`compute-server/src/main.py`) runs ML and vision workloads off the editor process over HTTP using MessagePack payloads and streamed events (`queued`, `progress`, `result`, `error`; protocol 4.1).

## Endpoints

| Endpoint | Purpose | Device |
| --- | --- | --- |
| `GET /` | Server status, protocol version, capabilities, Torch devices, and load | — |
| `GET /tts/models`, `/pneuma/models`, `/video-generation/models` | Available model catalogs | — |
| `PUT /compute/device?device=<id>` | Select active device (`cpu`, `cuda:0`, …) | — |
| `PUT /compute/jobs/{job_id}/heartbeat`, `DELETE /compute/jobs/{job_id}` | Job keepalive and cancellation (matched by `Shrimply-Job-ID` UUID header) | — |
| `POST /transcriptions` | Speech-to-text (Parakeet, Qwen3 ASR, Whisper, Distil-Whisper); 16 kHz segment indices | CUDA or CPU |
| `POST /speech` | Text-to-speech (Qwen3 TTS, IndexTTS 2 / 2.5); returns WAV | CUDA or CPU |
| `POST /pneuma/conversions` | Voice conversion (Pneuma, local `.safetensors`/`.pth` weights); returns WAV | CUDA or CPU |
| `POST /ocr` | Preview text recognition (`PP-OCRv6-small`) from one PNG | CUDA or CPU |
| `POST /sam2/analyses` | Video segmentation (SAM 2.1) from a frame archive | CUDA or CPU |
| `POST /3dtracking/analyses` | 3D camera tracking (COLMAP, VGGT-SLAM) from a frame archive | COLMAP: CUDA/CPU; VGGT-SLAM: CUDA |
| `POST /video-generations` | Video generation (MiniMax H3, Wan 2.1 / 2.2) | CUDA only |

## Media formats and limits

Audio endpoints accept encoded audio (`{kind: "encoded", data: <bytes>}`, decoded via PyAV/FFmpeg) or interleaved little-endian float32 PCM (`{kind: "pcm", data: <bytes>, sample_rate, channels}`). Images use Pillow raster decoders (EXIF-transposed to RGB; EPS, PDF, PSD, and WMF are rejected).

- **Audio:** 512 MiB decoded limit; 512 MiB upload limit for transcription; 64 MiB upload limit for TTS (15 s reference max) and voice conversion.
- **OCR:** PNG up to 64 MiB and 35,389,440 pixels.
- **Video generation:** 256 MiB per reference item, 512 MiB combined media.
- **Frame archives:** 8 GiB max archive (SAM 2: 1024×1024 frames, 16 MiB/frame; 3D tracking: 64 MiB/JPEG frame).

See [Licenses](licenses.md) for AGPL and model weight terms.
