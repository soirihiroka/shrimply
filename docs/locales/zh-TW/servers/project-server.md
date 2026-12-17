# 專案伺服器

在本機或遠端機器上託管共享 Shrimply 專案、修訂歷程、同步媒體與即時擷取工作階段
（預設連接埠 `27486`）。

## 使用 Docker Compose 執行

建立包含憑證的 `project-server.env`（此帳號可存取伺服器上的所有專案）：

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

將 `compose.yaml` 儲存在 `project-server.env` 旁，並使用 `docker compose up -d`
啟動容器：

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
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

此設定會繫結至 `127.0.0.1:27486`，適用於本機存取或反向代理。若要啟用自動 DNS-SD
探索的區域網路直接存取，請將 `ports` 替換為 `network_mode: host`，並設定
`SHRIMPLY_PROJECT_SERVER_NAME`，避免 Docker 廣播容器 ID。

## 連線至 Shrimply

1. 開啟 **設定 → 伺服器 → 專案伺服器**，新增伺服器 URL（例如
   `http://127.0.0.1:27486`）並登入，或從 [CLI](../editor/cli.md) 執行
   `shrimply project login`。不含通訊協定的主機名稱會先嘗試 HTTPS，再嘗試連接埠
   `27486` 的 HTTP。
2. 建立新專案時在 **位置** 下選擇該伺服器，或從啟動器開啟現有的共享專案。

位於反向代理後方時，請終止 HTTPS 並以明文 HTTP/2 轉送 `GET /v1`、
`/shrimply.project.v4.ProjectSignIn/*` 與
`/shrimply.project.v4.ProjectService/*`，同時移除任何 URL 路徑前綴。

## 共享專案與版本歷程

協作者各自維持獨立的播放頭與選取範圍。互不重疊的編輯會自動合併至最新修訂版本；
進行即時編輯時需要保持伺服器連線。

- 使用 **另存新檔** 可匯出獨立的 `.shrimp` 檔案與相鄰的 `.media` 資料夾
  （請將兩者一併移動）。
- 將 [Blender](../editor/integrations/blender.md) 與
  [Manim](../editor/integrations/manim.md) 場景加入共享專案前，請先算繪成媒體檔案。
- **設定 → 快取 → 清除** 會移除本機下載的媒體與釘選的遠端 Ebi 資源，不會影響伺服器儲存空間。

### CLI 版本歷程

請同時升級 Shrimply 與專案伺服器。在 CLI 中以 `SERVER_URL#PROJECT_UUID` 指定共享專案：

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

省略 `--dry-run` 即可將還原的修訂版本發佈為新的最新版本（若在此期間已有較新的編輯寫入，
`--expected-head` 會中止作業）。

### 內嵌專案文字檔案

專案可在區分大小寫的路徑下內嵌指令碼與文字資料：

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

內嵌的 Ebi 指令碼會在專案檔案樹內解析相對匯入，而共享 Ebi 指令碼所抓取的遠端 HTTP
資源會釘選在伺服器上供所有協作者共用。

## 儲存空間、設定與升級

容器會一併儲存 `/data/projects.sqlite` 與 `/data/projects.sqlite.blobs/`。若要以
bind-mount 掛載主機目錄取代具名磁碟區，請讓 UID/GID `10001` 具備寫入權限（例如執行
`sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`），並掛載至 `/data`。
備份或一併搬移這兩個路徑前，請先停止伺服器。

### 環境變數與 CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS` 預設為 `0.0.0.0:27486`；在 Docker 中 `DATABASE_PATH` 預設為
`/data/projects.sqlite`（`--version` 與 `--build-info` 會輸出版本中繼資料後結束）。

| 變數 | 必填 | 預設值 | 說明 |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | 是 | 無 | 登入使用者名稱（不可為空，不可包含 `:`）。 |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | 是 | 無 | 登入密碼（不可為空）。 |
| `SHRIMPLY_PROJECT_SERVER_NAME` | 否 | 主機名稱 | 目錄與區域網路探索的顯示名稱（最多 80 字元）。 |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | 否 | 開啟（非迴環位址） | 設為 `0` 以停用區域網路 DNS-SD（`_shrimply._tcp.local.`）。 |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | 否 | 關閉 | 來自 `packaging/project-server-maintenance.py` 的 Unix 通訊端路徑，供遠端重啟與升級使用。 |
| `SHRIMPLY_BUILD_GIT_HASH` | 否 | 無 | 遠端維護驗證所需的 40 字元提交 SHA。 |

### 遠端重啟與升級

在 Linux Docker Compose 主機上，於 Compose 旁執行維護管理程式：

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

將 `./project-server-maintenance:/maintenance` 以 bind-mount 掛載進容器（請掛載目錄本身，
而非通訊端檔案），設定
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`；若使用反向代理，
請同時轉送 `/shrimply.project.maintenance.v1.ProjectMaintenance/*`。

| 選項 | 預設值 | 說明 |
| --- | --- | --- |
| `--compose-file` | 必填 | `compose.yaml` 的路徑。 |
| `--socket` | 必填 | Unix 通訊端的主機路徑。 |
| `--service` | `shrimply-project-server` | Compose 服務名稱。 |
| `--server-uid` | `10001` | 允許連線至通訊端的主機 UID。 |
| `--pull` | 關閉 | 每 5 分鐘輪詢登錄檔以檢查升級（否則每 15 秒檢查本機映像檔以執行重啟）。 |
