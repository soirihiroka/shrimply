# 伺服器開發

在儲存庫根目錄透過 `Makefile` 執行或檢查任一款伺服器，或使用 Docker 建置本機容器映像檔。

## 專案伺服器

### 從原始碼執行

於 Shell 中匯出[伺服器憑證](project-server.md#run-with-docker-compose)並執行：

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server` 會繫結至 `127.0.0.1:27486`（迴環位址會停用區域網路探索），
並將資料寫入 `target/project-server-dev.sqlite` 與 `target/project-server-dev.sqlite.blobs/`。

### 建置 Docker 映像檔

專案伺服器在 `project-server/` 下擁有獨立的 Cargo 工作區與鎖定檔。請於儲存庫根目錄建置：

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

傳入 `SHRIMPLY_BUILD_GIT_HASH` 會填入 `--build-info` 與 `GET /v1`，讓
[遠端維護](project-server.md#remote-restart-and-upgrade)可驗證暫存的建置版本。

## 運算伺服器

### 從原始碼執行

需要 Python 3.14 與 `uv`。請於儲存庫根目錄執行：

```console
$ make dev-compute-server
$ make compute-server-check
```

### 建置 Docker 映像檔

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

若要建置 CUDA 13.0 版本，請傳入 `--build-arg CUDA_VERSION=13.0`。
