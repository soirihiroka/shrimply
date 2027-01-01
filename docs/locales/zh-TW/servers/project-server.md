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

桌面資料庫與共享專案使用相同的歷史紀錄圖。請在編輯器中開啟 **專案設定 → 紀錄**，或在啟動器中開啟 **屬性 → 紀錄**。該圖會顯示所有分支，並以最新修訂版本為優先。每個圓點代表一個修訂版本。沿著彩色線條向下追蹤即可查看分支的起點。**HEAD** 標示目前開啟的分支，星號則標示預設分支。

選取修訂版本即可在圖表下方檢視其說明，以及相較於父版本的變更。每個已編輯的屬性都會同時顯示舊值與新值，例如 **畫布寬度** 1920 → 1080。在側邊欄選取分支或檢查點即可跳轉至該處。在列上按右鍵或開啟 **⋮** 選單以操作該修訂版本。**從此處比較** 會將所選修訂版本設為起點，直到您停止比較為止。

使用箭頭展開或收合編輯紀錄。即使群組已收合，分岔點仍會保持可見。圖表只會在建立編輯的分支上顯示一次繼承的編輯。

- **預覽** 會在獨立的桌面視窗中開啟一份唯讀複本。
- **切換至此版本** 會開啟任意修訂版本的可編輯複本。您儲存的第一筆變更會在該修訂版本建立新分支。若未編輯即關閉，則不會留下新分支。
- 選取修訂版本以開啟其分支、重新命名或 **設為預設**。變更預設值會影響未來的開啟行為。已在某分支上工作的協作者仍會留在該分支。
- **建立檢查點…** 可為修訂版本設定標題與選用說明。檢查點會將自上一個檢查點以來的所有編輯（包含協作者的變更）歸為一組。後續編輯則會在分支頂端形成新群組。展開任意群組即可比較、簽出或在個別編輯上建立檢查點。展開狀態僅套用於您的本機檢視。
- 檢查點會出現在所有包含該修訂版本的分支上。例如，在線性歷史紀錄中，於修訂版本 10 與 30 的檢查點之間，在修訂版本 20 新增檢查點會將群組拆分為 11–20 與 21–30。移除該檢查點則會重新合併群組。所有修訂版本都會保持可用。

同一分支上的協作者保有各自獨立的播放頭與選取範圍。Shrimply 會自動將相容的編輯套用至最新修訂版本。若並行編輯發生衝突，**另存為新分支** 會將您的草稿保留在獨立分支上並開啟它。**重新載入分支** 在以共享版本取代您的草稿前會要求確認。進行作用中編輯需要連線至伺服器。每個修訂版本最多只有一個父版本，不支援跨分支合併。

- **另存為…** 會將目前的共享修訂版本儲存為新的本機 `.shrimplydb` 專案或 `.shrimp` 快照。伺服器歷史紀錄會留在伺服器上。請將相鄰的 `.media` 資料夾與儲存的檔案一同保留。
- [Blender](../editor/integrations/blender.md) 與 [Manim](../editor/integrations/manim.md) 場景僅支援本機桌面專案——它們會執行外部本機工具，並依賴未打包至伺服器的本機匯入項目或外部資產。請先將其算繪為媒體檔案，再加入共享專案。
- **設定 → 快取 → 清除** 會移除本機下載的媒體與釘選的遠端 Ebi 資產，且不會影響伺服器儲存空間。

### CLI 版本歷程

請將 Shrimply 與 Project Server 一同升級。在 CLI 中使用 `SERVER_URL#PROJECT_UUID` 指定共享專案，以跟隨其目前的預設分支。

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history branches
shrimply --project "$shared_project" project history list --grouped
shrimply --project "$shared_project" project history checkout --revision 8
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history checkpoint --revision 12 --name 'Review cut' --description 'Trimmed the opening scene'
shrimply --project "$shared_project" --dry-run project history remove-checkpoint --revision 12
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

將 `checkout` 或 `branches` 傳回的 `target` 作為下一個 `--project` 引數，即可停留在該分支上。每次簽出都會建立新的目標，請重複使用相同的目標以繼續編輯。使用來自 `branches` 的分支 ID 搭配 `project history rename-branch --branch UUID --name NAME` 與 `project history make-default --branch UUID`。省略 `--grouped` 即可列出每筆編輯。

在 `restore` 中省略 `--dry-run`，即可將還原的修訂版本發佈為新的分支頂端（若期間已有較新編輯送入，`--expected-head` 會中止操作）。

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

容器會將 `/data/projects.sqlite` 與 `/data/projects.sqlite.blobs/` 儲存在一起。若要掛載主機目錄而非命名磁碟區，請確保 UID/GID `10001` 具有寫入權限（例如 `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`）並掛載至 `/data`。備份或同時移動這兩個路徑前，請先停止伺服器。

針對專案通訊協定 7，請將編輯器與伺服器一同升級。首次啟動前請先備份這兩個路徑。升級作業會將現有修訂版本置於 **Main**、保留其 ID，並將現有版本名稱轉換為檢查點。若要復原，請同時還原升級前的資料庫與 blobs。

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
