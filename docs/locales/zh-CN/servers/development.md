# 服务器开发

在仓库根目录通过 `Makefile` 运行或检查任一服务器，或使用 Docker 构建本地容器镜像。

## 项目服务器

### 从源码运行

在 Shell 中导出[服务器凭据](project-server.md#run-with-docker-compose)，然后运行：

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server` 会绑定到 `127.0.0.1:27486`（回环地址上自动禁用局域网发现），
并将数据写入 `target/project-server-dev.sqlite` 和 `target/project-server-dev.sqlite.blobs/`。

### 构建 Docker 镜像

项目服务器在 `project-server/` 下拥有独立的 Cargo 工作区和锁文件。请在仓库根目录构建：

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

传入 `SHRIMPLY_BUILD_GIT_HASH` 会填充 `--build-info` 和 `GET /v1`，以便
[远程维护](project-server.md#remote-restart-and-upgrade)验证暂存的构建版本。

## 计算服务器

### 从源码运行

需要 Python 3.14 和 `uv`。在仓库根目录运行：

```console
$ make dev-compute-server
$ make compute-server-check
```

### 构建 Docker 镜像

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

如需 CUDA 13.0 变体，请传入 `--build-arg CUDA_VERSION=13.0`。
