# How It Works

The compute server is a standalone Python service (`compute-server/src/main.py`)
that runs ML and vision workloads off the editor process. Shrimply talks to it
over HTTP using MessagePack payloads and streamed event responses (protocol 4.1).

## Discovery and device selection

When Shrimply connects, it queries `GET /` to read the server's protocol
version, advertised capability list (such as `ocr:PP-OCRv6-small`), available
Torch devices, and current compute load. Model catalogs for TTS, voice
conversion, and video generation are fetched on demand from `/tts/models`,
`/pneuma/models`, and `/video-generation/models`.

Changing the active device in Shrimply sends `PUT /compute/device?device=<id>`
(`cpu`, `cuda:0`, and so on). Capabilities that require CUDA—video generation
and VGGT-SLAM—are hidden when the server runs on CPU.

## Job lifecycle and streaming

Inference requests attach a `Shrimply-Job-ID` UUID header and receive a
streamed sequence of MessagePack events (`queued`, `progress`, and a terminal
`result` or `error`):

- **Heartbeats:** While a job is active, the editor sends periodic
  `PUT /compute/jobs/{job_id}/heartbeat` requests so abandoned work is cleaned
  up if a client disconnects.
- **Cancellation:** Cancelling a task in Shrimply issues
  `DELETE /compute/jobs/{job_id}` to abort the running or queued job.
- **Model downloads:** Weights download lazily on first use into
  `.docker/huggingface` (and voice conversion checkpoints are read from
  `.docker/pneuma/models`). Download progress streams through the same job
  channel.

## Capabilities

| Endpoint | Service | Device | Notes |
| --- | --- | --- | --- |
| `POST /transcriptions` | Speech-to-text (Parakeet, Qwen3 ASR, Whisper, Distil-Whisper) | CUDA or CPU | Produces timed segments indexed at 16 kHz. |
| `POST /speech` | Text-to-speech (Qwen3 TTS, IndexTTS 2 / 2.5) | CUDA or CPU | Supports built-in voices, cloning, and caption timing; returns WAV. |
| `POST /pneuma/conversions` | Voice conversion (Pneuma) | CUDA or CPU | Uses local `.safetensors` / `.pth` weights in `.docker/pneuma/models`; returns WAV. |
| `POST /ocr` | Preview text recognition (`PP-OCRv6-small`) | CUDA or CPU | Accepts one PNG frame and returns reading-order lines, normalized quads, and token spans. |
| `POST /sam2/analyses` | Video segmentation (SAM 2.1 tiny / small / base-plus / large) | CUDA or CPU | Tracks point/box prompts across a frame archive to build an alpha mask. |
| `POST /3dtracking/analyses` | 3D camera tracking (COLMAP, VGGT-SLAM) | COLMAP: CUDA/CPU; VGGT-SLAM: CUDA | Estimates a camera trajectory from a frame archive. |
| `POST /video-generations` | Video generation (MiniMax H3, Wan 2.1 / 2.2) | CUDA only | Generates clips from text and optional reference images, video, or audio. |

## Media formats and limits

Audio endpoints accept either encoded audio buffers (WAV, MP3, FLAC, AIFF,
M4A/AAC, ALAC, Ogg/Vorbis/Opus—detected by content via PyAV/FFmpeg and
resampled to the model's rate) or raw interleaved little-endian float32 PCM.
Image inputs use Pillow raster decoders (EXIF-transposed to RGB, transparent
pixels composited onto white, first frame for animated inputs; EPS/PDF/PSD/WMF
are rejected).

- **Audio limits:** 512 MiB decoded audio limit across audio endpoints; 64 MiB
  upload limit for TTS references (max 15 seconds) and voice conversion; 512 MiB
  upload limit for transcription.
- **OCR:** single PNG up to 64 MiB and 35,389,440 pixels.
- **Video generation:** 256 MiB per reference item, 512 MiB combined media.
- **Frame archives:** 8 GiB max archive for SAM 2 (1024×1024 frames, 16 MiB
  max per frame) and 3D tracking (64 MiB max per JPEG frame).

For wire-level schemas and legacy compatibility details, see
[compute-server/PROTOCOL.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/PROTOCOL.md).
For model weight restrictions, see [Licenses](licenses.md).
