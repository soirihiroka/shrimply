# 计算服务器安装

在本地或远程 Linux 机器上运行 Shrimply 的推理工作负载——包括语音、OCR、图像分割、3D 追踪以及视频生成。

## 使用 Docker Compose 运行

在 x86-64 Linux 上，安装带有 Compose 的 Docker。使用 GPU 需要安装 NVIDIA Container Toolkit 以及 [Docker Compose 2.30.0 或更高版本](https://docs.docker.com/reference/compose-file/container-spec/#gpus)。

将 [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml) 保存到单独的目录中：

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

启动服务器：

```console
$ docker compose up -d
```

模型会在首次使用时自动下载。Compose 会将 Hugging Face 缓存保存在 `compose.yaml` 同级的 `.docker/huggingface` 目录中。本地音色转换模型（`.safetensors` 或 `.pth`）位于 `.docker/pneuma/models`。

### GPU 与 CPU

Compose 默认使用 **CUDA 12.6** 镜像。若使用 Turing 或更新架构的 NVIDIA GPU 及兼容驱动程序并需启用 **CUDA 13.0**：

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

如果仅使用 CPU，请从 `compose.yaml` 中移除 `gpus: all`。视频生成和 VGGT-SLAM 摄像机追踪需要 CUDA；语音、OCR、图像分割和 COLMAP 追踪可以在 CPU 上运行。

## 连接 Shrimply

在**设置 → 服务器 → 推理服务器**中，添加 `http://127.0.0.1:8787` 或远程主机的 URL，然后在**计算**下选择一个设备。

Compose 使用主机网络（host networking）。由于计算 API 没有内置身份验证，请仅限受信任的客户端访问。

有关请求生命周期、功能和限制，请参阅[工作原理](index.md)；有关 AGPL 和模型权重条款，请参阅[许可证](licenses.md)。
