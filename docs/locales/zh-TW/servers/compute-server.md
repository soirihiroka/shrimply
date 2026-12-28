# 運算伺服器

在本機或遠端 x86-64 Linux 機器上執行 Shrimply 的語音、OCR、影片分割、3D 攝影機追蹤與
影片生成模型。在編輯器介面中，運算伺服器會顯示於 **設定 → 伺服器 → 推理伺服器**。

## 使用 Docker Compose 執行

在 x86-64 Linux 上安裝含 Compose 的 Docker。GPU 加速需要 NVIDIA Container Toolkit 與
[Docker Compose 2.30.0 或更新版本](https://docs.docker.com/reference/compose-file/container-spec/#gpus)。

將 [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
儲存到專屬目錄：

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

啟動容器：

```console
$ docker compose up -d
```

模型會於首次使用時下載至 `compose.yaml` 旁的 `.docker/huggingface`。請將本機
Pneuma 聲音轉換權重（`.safetensors` 或 `.pth`）放置於 `.docker/pneuma/models`。

### GPU 與 CPU 映像檔

- - 預設映像檔為 CUDA 12.6（`tumbleweed`，Dev 頻道則為 `dev`）。
- CUDA 13.0（適用於搭配相容驅動程式的 Turing 或更新架構 NVIDIA GPU）：

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- 從 `compose.yaml` 移除 `gpus: all`。語音、OCR、SAM 2 分割與 COLMAP 攝影機追蹤可在
  CPU 上執行；影片生成與 VGGT-SLAM 則需要 CUDA。

## 連線至 Shrimply

1. 開啟 **設定 → 伺服器 → 推理伺服器**，新增 `http://127.0.0.1:27487`（或遠端主機的 URL）。
2. 在 **運算** 下選擇使用中的裝置（`cuda:0`、`cpu` 等）。

Compose 使用主機網路且伺服器不含內建驗證，因此請將連接埠 `27487` 限制為僅供受信任用戶端存取，
或置於具備驗證機制的代理伺服器後方。

## 支援的工作負載

請參閱[本機 AI](../editor/integrations/local-ai.md)瞭解如何在編輯器中使用各項工具，
並參閱[授權條款](../licenses.md#compute-server-and-model-weights)瞭解 AGPLv3 與模型權重條款。

| 編輯器工具 | 模型 | 裝置 |
| --- | --- | --- |
| 轉錄（語音轉文字字幕） | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA 或 CPU |
| 文字轉語音與生成語音 | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA 或 CPU |
| 變聲音訊修改器 | Pneuma（本機 `.safetensors` / `.pth` 權重） | CUDA 或 CPU |
| 暫停預覽中的文字選取（OCR） | PP-OCRv6-small | CUDA 或 CPU |
| Segment Anything 2 點陣修改器 | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA 或 CPU |
| 3D 片段的 3D 攝影機追蹤 | COLMAP（CUDA 或 CPU）、VGGT-SLAM（僅限 CUDA） | CUDA 或 CPU |
| 影片生成片段 | MiniMax H3, Wan 2.1 / 2.2 | 僅限 CUDA |
