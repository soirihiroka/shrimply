# 專案伺服器安裝

## 使用 Docker 執行

建立包含憑證的 `project-server.env`（此帳號可存取伺服器上的所有專案）：

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

將 `compose.yaml` 儲存在 `project-server.env` 旁邊，並使用 `docker compose up -d` 啟動：

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:dev
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

這會繫結至 `127.0.0.1:27486`，以供本機使用或搭配反向代理伺服器。若要啟用 DNS-SD 探索並直接從區域網路存取，請將 `ports` 替換為 `network_mode: host`，並設定 `SHRIMPLY_PROJECT_SERVER_NAME`，以避免 Docker 回報容器 ID。

## 儲存空間

伺服器會將 `/data/projects.sqlite`（中繼資料與內嵌文字）與 `/data/projects.sqlite.blobs/`（內容定址媒體，由資料庫路徑附加 `.blobs` 衍生而來）儲存在一起。

若要繫結掛載主機目錄而非使用具名磁碟區，請讓目錄可供容器 UID/GID `10001` 寫入（例如 `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`），並掛載至 `/data`（亦可選擇將第二顆磁碟掛載至 `/data/projects.sqlite.blobs`）。備份或一併移動這兩個路徑之前，請先停止伺服器。

## 設定

### 環境變數

| 變數 | 必填 | 預設值 | 說明 |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | 是 | — | 登入使用者名稱（不可為空，且不可包含 `:`）。 |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | 是 | — | 登入密碼（不可為空）。 |
| `SHRIMPLY_PROJECT_SERVER_NAME` | 否 | 主機名稱 | 用於 `GET /v1`、目錄及區域網路探索的顯示名稱（最多 80 個字元）。 |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | 否 | 開啟（非迴路） | 設為 `0` 可停用區域網路 DNS-SD（`_shrimply._tcp.local.`）。 |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | 否 | 關閉 | 來自 `packaging/project-server-maintenance.py` 的 Unix socket 路徑，用於遠端重新啟動／升級。 |
| `SHRIMPLY_BUILD_GIT_HASH` | 否 | — | 由 `GET /v1` 與 `--build-info` 回報的 40 字元提交 SHA（遠端維護所需）。 |

### CLI 引數

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- `LISTEN_ADDRESS` 預設為 `0.0.0.0:27486`。
- `DATABASE_PATH` 在 Docker 中預設為 `/data/projects.sqlite`。
- `--version` 與 `--build-info` 會印出版本／協定中繼資料並結束。

## 從 Shrimply 連線

1. 在**設定 → 伺服器 → 專案伺服器**中新增伺服器網址（例如 `http://127.0.0.1:27486`）並登入（或使用 `shrimply project login`）。僅輸入主機名稱時會先嘗試 HTTPS，再嘗試連接埠 `27486` 上的 HTTP。
2. 從啟動器[建立或開啟共享專案](index.md#shared-projects)。

在反向代理伺服器後方運作時，請終止 HTTPS 並透過純文字 HTTP/2 轉發 `GET /v1`、`/shrimply.project.v4.ProjectSignIn/*` 與 `/shrimply.project.v4.ProjectService/*`（並移除任何網址路徑前綴）。

## 遠端重新啟動與升級

在 Linux Docker Compose 主機上執行維護管理員：

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

將 `./project-server-maintenance:/maintenance` 繫結掛載至容器（而非 socket 檔案本身），設定 `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`，若使用反向代理伺服器，請一併轉發 `/shrimply.project.maintenance.v1.ProjectMaintenance/*`。

| 選項 | 預設值 | 說明 |
| --- | --- | --- |
| `--compose-file` | 必填 | `compose.yaml` 的路徑。 |
| `--socket` | 必填 | Unix socket 的主機路徑。 |
| `--service` | `shrimply-project-server` | Compose 服務名稱。 |
| `--server-uid` | `10001` | 允許連線至該 socket 的主機 UID。 |
| `--pull` | 關閉 | 每 5 分鐘輪詢登錄檔以檢查升級（否則每 15 秒檢查一次本機映像檔以執行重新啟動）。 |
