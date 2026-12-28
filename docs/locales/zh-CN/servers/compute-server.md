# 计算服务器

在本地或远程 x86-64 Linux 机器上运行 Shrimply 的语音、OCR、视频分割、3D 摄像机跟踪和
视频生成模型。在编辑器界面中，计算服务器位于 **设置 → 服务器 → 推理服务器**。

## 使用 Docker Compose 运行

在 x86-64 Linux 上安装带 Compose 的 Docker。GPU 加速需要 NVIDIA Container Toolkit
以及 [Docker Compose 2.30.0 或更高版本](https://docs.docker.com/reference/compose-file/container-spec/#gpus)。

将 [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
保存到单独的目录中：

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

启动容器：

```console
$ docker compose up -d
```

模型会在首次使用时下载到 `compose.yaml` 同级的 `.docker/huggingface` 中。请将本地
Pneuma 声音转换权重（`.safetensors` 或 `.pth`）放入 `.docker/pneuma/models`。

### GPU 与 CPU 镜像

- - 默认镜像为 CUDA 12.6（`tumbleweed`，Dev 通道为 `dev`）。
- CUDA 13.0（适用于配备兼容驱动的 Turing 及更新架构 NVIDIA GPU）：

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- 从 `compose.yaml` 中移除 `gpus: all`。语音、OCR、SAM 2 分割和 COLMAP 摄像机跟踪
  可在 CPU 上运行；视频生成和 VGGT-SLAM 需要 CUDA。

## 连接 Shrimply

1. 打开 **设置 → 服务器 → 推理服务器**，添加 `http://127.0.0.1:27487`（或远程主机的 URL）。
2. 在 **计算** 下选择活动设备（`cuda:0`、`cpu` 等）。

Compose 使用宿主机网络，且服务器不提供内置身份验证，因此请将 `27487` 端口限制为仅受信任
客户端访问，或将其置于带身份验证的代理之后。

## 支持的工作负载

请参阅[本地 AI](../editor/integrations/local-ai.md)了解编辑器中各工具的使用方式，
并参阅[许可证](../licenses.md#compute-server-and-model-weights)了解 AGPLv3 与模型权重条款。

| 编辑器工具 | 模型 | 设备 |
| --- | --- | --- |
| 转录（语音转文本字幕） | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA 或 CPU |
| 文本转语音与生成语音 | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA 或 CPU |
| 变声音频修改器 | Pneuma（本地 `.safetensors` / `.pth` 权重） | CUDA 或 CPU |
| 暂停预览中的文本选择（OCR） | PP-OCRv6-small | CUDA 或 CPU |
| Segment Anything 2 光栅修改器 | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA 或 CPU |
| 3D 片段的 3D 摄像机跟踪 | COLMAP（CUDA 或 CPU）、VGGT-SLAM（仅 CUDA） | CUDA 或 CPU |
| 视频生成片段 | MiniMax H3, Wan 2.1 / 2.2 | 仅 CUDA |
