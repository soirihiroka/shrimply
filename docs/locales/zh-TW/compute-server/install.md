# 運算伺服器安裝

在本機或遠端 Linux 機器上執行 Shrimply 的推論工作負載——包含語音、OCR、分割、3D 追蹤與影片生成。

## 使用 Docker Compose 執行

在 x86-64 Linux 上，安裝 Docker 與 Compose。使用 GPU 加速需要 NVIDIA Container Toolkit 與 [Docker Compose 2.30.0 或更新版本](https://docs.docker.com/reference/compose-file/container-spec/#gpus)。

將 [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml) 儲存至獨立目錄中：

```docker-compose
name: server

services:
  server:
    image: ghcr.io/soirihiroka/shrimply-compute:${SHRIMPLY_SERVER_TAG:-dev}
    gpus: all
    network_mode: host
    volumes:
      - ./.docker/huggingface:/root/.cache/huggingface
      - ./.docker/pneuma/models:/app/models
    healthcheck:
      test: curl -fso /dev/null http://localhost:8787/
      interval: 10s
      timeout: 3s
      retries: 3
      start_period: 5m
```

啟動伺服器：

```console
$ docker compose up -d
```

模型會在首次使用時下載。Compose 會將 Hugging Face 快取保留在 `compose.yaml` 旁的 `.docker/huggingface`。本機語音轉換模型（`.safetensors` 或 `.pth`）則存放於 `.docker/pneuma/models`。

### GPU 與 CPU

Compose 預設使用 **CUDA 12.6** 映像檔。若要在具備 Turing 或更新架構的 NVIDIA GPU 與相容驅動程式的環境中使用 **CUDA 13.0**：

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

若僅使用 CPU，請從 `compose.yaml` 移除 `gpus: all`。影片生成與 VGGT-SLAM 攝影機追蹤需要 CUDA；語音、OCR、分割與 COLMAP 追蹤則可在 CPU 上執行。

## 連線至 Shrimply

在 **設定 → 伺服器 → 推論伺服器** 中，新增 `http://127.0.0.1:8787` 或遠端主機的 URL，然後在 **運算** 下選取裝置。

Compose 使用主機網路模式。由於運算 API 沒有內建驗證機制，請限制僅供受信任的用戶端存取。

關於請求生命週期、功能與限制，請參閱[運作原理](index.md)；關於 AGPL 與模型權重條款，請參閱[授權條款](licenses.md)。
