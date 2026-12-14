# Como funciona

O servidor de computação (`compute-server/src/main.py`) executa cargas de trabalho de ML e visão computacional fora do processo do editor via HTTP usando payloads MessagePack e eventos em streaming (`queued`, `progress`, `result`, `error`; protocolo 4.1).

## Endpoints

| Endpoint | Finalidade | Dispositivo |
| --- | --- | --- |
| `GET /` | Status do servidor, versão do protocolo, capacidades, dispositivos Torch e carga | — |
| `GET /tts/models`, `/pneuma/models`, `/video-generation/models` | Catálogos de modelos disponíveis | — |
| `PUT /compute/device?device=<id>` | Seleciona o dispositivo ativo (`cpu`, `cuda:0`, …) | — |
| `PUT /compute/jobs/{job_id}/heartbeat`, `DELETE /compute/jobs/{job_id}` | Manutenção de conexão (keepalive) e cancelamento de tarefas (correspondidos pelo cabeçalho UUID `Shrimply-Job-ID`) | — |
| `POST /transcriptions` | Fala para texto (Parakeet, Qwen3 ASR, Whisper, Distil-Whisper); índices de segmento em 16 kHz | CUDA ou CPU |
| `POST /speech` | Texto para fala (Qwen3 TTS, IndexTTS 2 / 2.5); retorna WAV | CUDA ou CPU |
| `POST /pneuma/conversions` | Conversão de voz (Pneuma, pesos locais `.safetensors`/`.pth`); retorna WAV | CUDA ou CPU |
| `POST /ocr` | Reconhecimento de texto de pré-visualização (`PP-OCRv6-small`) a partir de um PNG | CUDA ou CPU |
| `POST /sam2/analyses` | Segmentação de vídeo (SAM 2.1) a partir de um pacote de quadros | CUDA ou CPU |
| `POST /3dtracking/analyses` | Rastreamento de câmera 3D (COLMAP, VGGT-SLAM) a partir de um pacote de quadros | COLMAP: CUDA/CPU; VGGT-SLAM: CUDA |
| `POST /video-generations` | Geração de vídeo (MiniMax H3, Wan 2.1 / 2.2) | Apenas CUDA |

## Formatos de mídia e limites

Os endpoints de áudio aceitam áudio codificado (`{kind: "encoded", data: <bytes>}`, decodificado via PyAV/FFmpeg) ou PCM float32 little-endian intercalado (`{kind: "pcm", data: <bytes>, sample_rate, channels}`). As imagens usam decodificadores raster do Pillow (transpostas via EXIF para RGB; EPS, PDF, PSD e WMF são rejeitados).

- **Áudio:** limite de 512 MiB decodificado; limite de envio de 512 MiB para transcrição; limite de envio de 64 MiB para TTS (máximo de 15 s de referência) e conversão de voz.
- **OCR:** PNG de até 64 MiB e 35.389.440 pixels.
- **Geração de vídeo:** 256 MiB por item de referência, 512 MiB de mídia combinada.
- **Pacotes de quadros:** pacote máximo de 8 GiB (SAM 2: quadros de 1024×1024, 16 MiB/quadro; rastreamento 3D: 64 MiB/quadro JPEG).

Consulte [Licenças](licenses.md) para os termos da AGPL e dos pesos de modelos.
