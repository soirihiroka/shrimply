# 運作方式

`shrimply-project-server` 透過 HTTP/2 上的 gRPC（協定 6，預設連接埠 `27486`）託管共享 Shrimply 專案、修訂歷程、內容定址媒體及即時擷取工作階段。

- **`GET /v1`** 回報協定版本、建置版本、Git 修訂版與伺服器名稱，供登入前進行相容性檢查。
- **區域網路探索**會在非迴路位址上透過 DNS-SD 公告 `_shrimply._tcp.local.`，除非設定了 `SHRIMPLY_PROJECT_SERVER_DISCOVERY=0`。
- **儲存空間**將中繼資料、修訂版本與內嵌文字檔案保存在單一 SQLite 資料庫中，並將去重複的二進位媒體保存在 `<database>.blobs/<sha256>`（支援續傳分塊上傳、位元組範圍讀取、共享波形峰值）。**清除快取**會移除本機已下載的媒體與 Ebi 資產。

## 共享專案

建立專案時請在**位置**下選擇您的[專案伺服器](install.md)，或從啟動器開啟現有的共享專案。協作者各自保留獨立的播放磁頭與選取範圍；非重疊的編輯會合併至最新修訂版本，而進行編輯時需要保持伺服器連線。

使用**另存新檔**可匯出本機 `.shrimp` 檔案與相鄰的 `.media` 資料夾（請將兩者一併移動）。在將 Blender 與 Manim 來源匯入共享專案之前，請先將其算繪為媒體檔案。伺服器也會依需求在已連線的主機之間轉發共享的即時擷取串流與遠端錄製內容。

## 版本歷程

每次發佈的編輯都會建立一個修訂版本。請一併升級 Shrimply 與專案伺服器。在 CLI 中使用 `SERVER_URL#PROJECT_UUID` 指定共享專案：

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

移除 `--dry-run` 即可將還原的修訂版本發佈為新的 head（若已有較新的編輯送達，`--expected-head` 會拒絕還原）。

## 專案文字檔案

專案可在區分大小寫的路徑下內嵌腳本與文字資料（最多 512 個檔案、單一檔案上限 256 KiB、總計上限 2 MiB）。摘要檢查可防止過時的寫入覆蓋並行編輯：

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

內嵌的 Ebi 腳本會在專案檔案樹狀結構內解析相對匯入；由共享 Ebi 腳本擷取的遠端 HTTP 資產會釘選於伺服器上，供所有協作者共用。
