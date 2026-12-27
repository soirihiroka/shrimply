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

這兩個指令都會回傳一個 `target`，你可以將其傳給 `--project` 或透過 `SHRIMPLY_PROJECT` 設定（本機 `.shrimp` 路徑或 `SERVER_URL#PROJECT_UUID`）。將 `SHRIMPLY_CLIP` 設為來自 `clips list` 的片段 UUID，即可避免重複指定片段目標。明確傳入的旗標會覆寫環境變數預設值。

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## 算繪專案

在不開啟編輯器的情況下算繪 `.shrimp` 專案（若存在使用中的工作階段，算繪將會使用其目前的快照）：

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

請先在編輯器中匯入[外部時間軸](interchange.md)並將其儲存為 `.shrimp`。Blender 與 Manim 來源必須先在**設定 → 受信任的來源**中核准。

## 播放效能基準測試

- `shrimply player performance --project project.shrimp` 會從已開啟的編輯器工作階段讀取滾動平均／P95／P99 時間數據（單位為奈秒）。
- `shrimply player benchmark --project project.shrimp --frames 120` 會在原生預覽背景工作程序上執行無介面的冷啟動與暖啟動測試，並回報吞吐量、延遲與各階段效能分析。
