# CLI

在桌面平台上，於**設定 → 整合 → 命令列**下選擇**安裝**，即可將 `shrimply` 與 `ebi` 加入你的 `PATH`（之後請重新開啟終端機）。`ebi` 連結會透過同一個執行檔執行 [Ebi CLI](../ebi/cli.md)。

## 尋找指令

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

使用 `--project PATH` 選擇專案，並使用 `--dry-run` 預覽支援的編輯操作。

## 專案與使用中的工作階段

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

這兩個指令都會傳回一個 `target`，您可將其傳遞給 `--project` 或透過 `SHRIMPLY_PROJECT` 設定（本機 `.shrimplydb` 路徑或 `SERVER_URL#PROJECT_UUID`）。將 `SHRIMPLY_CLIP` 設為 `clips list` 中的片段 UUID，即可避免重複輸入片段目標。明確指定的旗標會覆寫環境變數預設值。

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

建立新的桌面專案時，請選擇尚未使用的資料庫路徑。開啟現有的 `.shrimp` 快照可匯入全新複本。省略 `--destination` 則會在快照旁使用未重複的檔案名稱。

```console
$ shrimply --project demo.shrimplydb project create --name Demo
$ shrimply --project demo.shrimplydb project export --destination demo.shrimp
$ shrimply --project demo.shrimp project open --destination review.shrimplydb
$ shrimply --project review.shrimplydb project history list --grouped
$ shrimply --project review.shrimplydb project history checkout --revision 0
```

將傳回的 `target` 作為下一個 `--project` 引數，即可編輯該簽出版本。單純的資料庫路徑會跟隨預設分支。本機與共享專案皆使用相同的[歷史紀錄指令](../servers/project-server.md#cli-version-history)。

## 算繪專案

無需開啟編輯器即可算繪 `.shrimplydb` 專案（若存在作用中的工作階段，算繪將使用其目前的快照）：

```console
$ shrimply render --project project.shrimplydb -o video.mp4
$ shrimply render --help
```

請先在編輯器中匯入[外部時間軸](interchange.md)並將其儲存為 `.shrimplydb`。Blender 與 Manim 來源必須先在 **設定 → 受信任的來源** 中獲得核准。

## 播放效能基準測試

- `shrimply player performance --project project.shrimplydb` 會從開啟中的編輯器工作階段讀取滾動平均 / P95 / P99 計時資料（單位為奈秒）。
- `shrimply player benchmark --project project.shrimplydb --frames 120` 僅測量預覽背景工作程序。它會回報吞吐量、延遲與各階段效能分析。加入 `--replays 1` 可在吞吐量測試前，先以專案影格率進行一次初次播放與一次重複播放。使用 `--preview-extent '[1280,720]'` 可設定背景工作程序的預覽範圍。
- `shrimply player benchmark --project project.shrimplydb --editor --frames 120 --replays 1` 會開啟獨立的編輯器視窗，將前 120 個影格播放兩次，接著關閉視窗並回報結果。編輯器會使用其實際預覽尺寸。

兩種基準測試模式都會讀取已儲存的專案。使用 `--dry-run` 可在不啟動播放的情況下驗證請求，使用 `--if-revision REVISION` 則可要求特定的內容修訂版本。

請保持基準測試視窗可見，且不要變更播放控制與視窗大小。編輯器模式需要本機資料庫或共享專案。編輯器會使用其平常的音訊、時間軸與預覽設定進行播放。每次執行都會回報請求的預覽像素範圍，以及每個呈現畫面的紋理尺寸。無邊界預覽算繪的範圍值為 null。

`presentations` 中的每個項目都對應一個已排程的專案影格。它會記錄相對於播放開始時間的請求時間、背景工作程序完成時間與視窗呈現時間。呈現代表編輯器已將視窗緩衝區提交給合成器，這並不代表實際物理顯示器的掃描輸出時間。

- `latency_ns` 測量從播放時鐘上的排程影格邊界到呈現之間的時間，並以實際請求持續時間作為下限。
- `missed_frames` 包含延遲、略過與未呈現的影格。`max_consecutive_misses` 則提供最長的連續遺漏次數。
- `p95_ns` 會對整個測試回合進行排名。未呈現的影格會排在所有已測得延遲之後。若這使第 95 百分位數落入遺漏影格中，結果將為 null。
- `p95_delivery_interval_ns` 測量連續呈現畫面之間的間隔。`profile` 中的計時列僅涵蓋最近的取樣。
