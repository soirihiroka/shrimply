# 工作原理

计算服务器（`compute-server/src/main.py`）独立于编辑器进程运行，通过 HTTP 使用 MessagePack 载荷和流式事件（`queued`、`progress`、`result`、`error`；协议 4.1）执行机器学习与视觉工作负载。

## 端点

| 端点 | 用途 | 设备 |
| --- | --- | --- |
| `GET /` | 服务器状态、协议版本、功能、Torch 设备及负载 | — |
| `GET /tts/models`、`/pneuma/models`、`/video-generation/models` | 可用模型目录 | — |
| `PUT /compute/device?device=<id>` | 选择活动设备（`cpu`、`cuda:0` 等） | — |
| `PUT /compute/jobs/{job_id}/heartbeat`、`DELETE /compute/jobs/{job_id}` | 任务保活与取消（通过 `Shrimply-Job-ID` UUID 请求头匹配） | — |
| `POST /transcriptions` | 语音转文本（Parakeet、Qwen3 ASR、Whisper、Distil-Whisper）；16 kHz 分段索引 | CUDA 或 CPU |
| `POST /speech` | 文本转语音（Qwen3 TTS、IndexTTS 2 / 2.5）；返回 WAV | CUDA 或 CPU |
| `POST /pneuma/conversions` | 音色转换（Pneuma，本地 `.safetensors`/`.pth` 权重）；返回 WAV | CUDA 或 CPU |
| `POST /ocr` | 从单张 PNG 图像进行预览文本识别（`PP-OCRv6-small`） | CUDA 或 CPU |
| `POST /sam2/analyses` | 基于帧归档文件的视频分割（SAM 2.1） | CUDA 或 CPU |
| `POST /3dtracking/analyses` | 基于帧归档文件的 3D 摄像机追踪（COLMAP、VGGT-SLAM） | COLMAP：CUDA/CPU；VGGT-SLAM：CUDA |
| `POST /video-generations` | 视频生成（MiniMax H3、Wan 2.1 / 2.2） | 仅 CUDA |

## 媒体格式与限制

音频端点接受已编码音频（`{kind: "encoded", data: <bytes>}`，通过 PyAV/FFmpeg 解码）或交错小端序 float32 PCM（`{kind: "pcm", data: <bytes>, sample_rate, channels}`）。图像使用 Pillow 光栅解码器（根据 EXIF 旋转至 RGB；拒绝 EPS、PDF、PSD 和 WMF 格式）。

- **音频：** 解码后上限为 512 MiB；语音转文本上传上限为 512 MiB；TTS（参考音频最长 15 秒）与音色转换上传上限为 64 MiB。
- **OCR：** PNG 图像最大 64 MiB，像素数不超过 35,389,440。
- **视频生成：** 单个参考项上限为 256 MiB，媒体总计上限为 512 MiB。
- **帧归档文件：** 归档文件最大 8 GiB（SAM 2：1024×1024 帧，每帧 16 MiB；3D 追踪：每帧 JPEG 64 MiB）。

有关 AGPL 及模型权重条款，请参阅[许可证](licenses.md)。
