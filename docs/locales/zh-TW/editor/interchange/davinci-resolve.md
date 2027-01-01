# DaVinci Resolve

Shrimply 支援匯入原生 DaVinci Resolve 專案（`.drp`，從專案管理員匯出）與時間軸（`.drt`，從所選時間軸匯出）。若需更完整的特效、標記與速度保真度，或要將編輯內容匯出回 DaVinci Resolve，請使用 [OpenTimelineIO](otio.md)（`.otio`）、[Final Cut Pro XML](final-cut-pro.md)（`.fcpxml`）、[Final Cut Pro 7 XML](premiere.md)（`.xml`）或 [CMX 3600 EDL](edl.md)（`.edl`）。關於媒體路徑與 MKV/WebM 的處理方式，請參閱[時間軸交換](../interchange.md#media-handling)。

## 匯入（`.drp` / `.drt`）

僅會轉換下表中標示為**支援**與**近似**的項目；其餘項目皆會略過。

| DaVinci Resolve 功能 | 狀態 | 轉換結果 |
| --- | --- | --- |
| 時間軸選取 | 近似 | 若有辨識到作用中的時間軸則使用該時間軸，否則使用第一個時間軸。若要匯入其他時間軸，請分別匯出個別的 `.drt` 檔案。 |
| 專案名稱、影格率與畫布尺寸 | 支援 | 取自時間軸（若無則改用 Resolve 專案名稱）。 |
| 影片與音訊軌道 | 支援 | 依序匯入。 |
| 軌道旗標（可見性、靜音、鎖定、路由） | 未匯入 | 略過。 |
| 片段、剪輯位置、間隙、修剪與片段啟用狀態 | 支援 | 保留相對於時間軸起始點的位置、來源修剪、串流索引、媒體影格率與片段啟用狀態。 |
| 重疊片段 | 近似 | 移至相鄰軌道。 |
| 檔案型媒體參照 | 支援 | 會解析本機路徑，離線檔案則保留其路徑以供重新連結。沒有檔案來源的片段會略過。 |
| 複合片段與巢狀時間軸 | 近似 | 轉為折疊序列。影格率或畫布尺寸不同的巢狀時間軸會配合外層專案進行統一調整；調整後短於一個輸出影格的片段會略過。 |
| 轉場（`Sm2TiTransition`） | 近似 | 相鄰片段之間的影片與音訊轉場會成為相符的 Shrimply 剪輯點轉場；邊緣轉場會成為進場或退場淡變。 |
| 字幕（`SubtitleTrackVec`） | 近似 | 純文字字幕項目會以預設樣式匯入為 Shrimply 字幕；無法讀取的字幕項目會略過。 |
| 時間重設與速度變更 | 未匯入 | 略過；片段以正常速度播放。若要傳遞速度變更，請從 Resolve 匯出 `.otio` 或 `.fcpxml`。 |
| 特效、Fusion 標題與合成以及調色 | 未匯入 | 略過。 |
| 片段標記 | 未匯入 | 略過。若要傳遞標記，請從 Resolve 匯出 `.otio`、`.fcpxml` 或 `.xml`。 |
| Fairlight 音訊效果與路由 | 未匯入 | 略過。 |

## 匯出至 DaVinci Resolve

Shrimply 不會寫出原生的 `.drp` 或 `.drt` 資料庫。若要將 Shrimply 時間軸傳送至 DaVinci Resolve，請在**匯出 → 檔案類型**底下匯出 Resolve 支援的任一種交換格式：

- **[Final Cut Pro XML](final-cut-pro.md)**（`.fcpxml`）— 在關鍵影格、變形、裁切、混合模式、時間重設、標題、字幕與常見特效上具備最佳的整體保真度。
- **[Final Cut Pro 7 XML](premiere.md)**（`.xml`）— 適合包含連結視訊／音訊群組與關鍵影格之整數或 NTSC 時間軸的良好替代方案。
- **[OpenTimelineIO](otio.md)**（`.otio`）— 簡潔的剪輯結構、摺疊序列、固定速度與標記。
- **[CMX 3600 EDL](edl.md)**（`.edl`）— 適用於傳統套片（conform）工作流程的單軌剪接點、疊化與標記。
