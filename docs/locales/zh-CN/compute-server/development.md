# 计算服务器开发

需要 Python 3.14 和 `uv`。在仓库根目录下运行：

```console
$ make dev-compute-server
$ make compute-server-check
```

## 构建 Docker 镜像

```console
$ docker build -t shrimply-compute:local compute-server
```

传入 `--build-arg CUDA_VERSION=13.0` 可构建 CUDA 13.0 变体。有关 HTTP/MessagePack API 的说明，请参阅[工作原理](index.md)。
