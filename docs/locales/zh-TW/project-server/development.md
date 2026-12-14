# 專案伺服器開發

## 從原始碼執行

在您的 Shell 中匯出[伺服器憑證](install.md#run-with-docker)，然後從儲存庫根目錄執行以下指令。

```console
$ make dev-project-server
```

伺服器會繫結至 `127.0.0.1:27486`（在迴路介面上停用區域網路探索），並將資料儲存於 `target/project-server-dev.sqlite` 與 `target/project-server-dev.sqlite.blobs/`。請為協定 6 專案使用全新的儲存磁碟區。執行 `make project-server-check` 可對 Rust 伺服器進行靜態檢查。

## 建置 Docker 映像檔

從儲存庫根目錄建置容器。伺服器在 `project-server/` 下使用獨立的 Cargo 工作區與 lockfile。

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

傳入 `SHRIMPLY_BUILD_GIT_HASH` 會填入 `--build-info` 與 `GET /v1`，使遠端維護能驗證預備建置版本。請在您的 [Compose 檔案或 Docker 指令](install.md#run-with-docker)中使用 `shrimply-project:local` 作為映像檔。
