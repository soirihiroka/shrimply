# 项目服务器开发

## 从源码运行

在 shell 中导出[服务器凭据](install.md#run-with-docker)，然后从仓库根目录运行以下命令。

```console
$ make dev-project-server
```

服务器会绑定到 `127.0.0.1:27486`（回环地址上会禁用局域网发现），并将数据存储在 `target/project-server-dev.sqlite` 和 `target/project-server-dev.sqlite.blobs/` 中。对于协议 6 项目，请使用全新的存储卷。运行 `make project-server-check` 可对 Rust 服务器执行代码检查。

## 构建 Docker 镜像

从仓库根目录构建容器。该服务器在 `project-server/` 下使用独立的 Cargo 工作区和锁文件。

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

传入 `SHRIMPLY_BUILD_GIT_HASH` 会填充 `--build-info` 和 `GET /v1`，以便远程维护功能验证暂存的构建版本。在您的 [Compose 文件或 Docker 命令](install.md#run-with-docker) 中使用 `shrimply-project:local` 作为镜像。
