# OpenTimelineIO

Shrimply 支援匯入與匯出純 `.otio` 時間軸（`Timeline.1` / `Stack.1`）。匯入時，請在匯入對話方塊中選擇畫布尺寸與影格率（請盡量符合原始序列設定，以獲得最接近的時間對位）。關於媒體路徑與 MKV/WebM 的處理方式，請參閱[時間軸交換](../interchange.md#media-handling)。

僅會傳送標示為**支援**與**近似**的列；其餘項目皆會略過。

| OTIO 功能 | 匯入 | 匯出 | 備註 |
| --- | --- | --- | --- |
| 專案名稱 | 支援 | 支援 | 儲存為時間軸名稱（匯入時若無則改用 `.otio` 檔案名稱）。 |
| 畫布尺寸與影格率 | 不匯入 | 近似 | 核心 OTIO 不會儲存畫布尺寸；匯出會將專案影格率寫入 `RationalTime.1` 數值中，匯入時可自行選擇畫布尺寸與影格率。 |
| 影片與音訊軌道 | 支援 | 支援 | 軌道順序、啟用狀態與 Shrimply 軌道增益中繼資料支援雙向傳送。 |
| 片段、已停用的片段與間隙（`Clip.1`、`Clip.2`、`Gap.1`、`Filler.1`） | 支援 | 支援 | 剪接點、修剪、停用狀態與間隙皆可完整傳送。匯入會貼齊輸出影格格線並跳過短於一個影格的片段。 |
| 來源修剪與媒體時間碼 | 支援 | 支援 | 使用 `source_range` 與 `available_range`。 |
| 本機媒體（`ExternalReference.1`） | 支援 | 支援 | 支援絕對路徑、相對路徑與 `file:` URL。離線的本機檔案在匯入時會保留路徑以便重新連結。 |
| 巢狀堆疊與軌道 | 近似 | 近似 | 摺疊序列會作為已套用修剪的巢狀 `Stack.1` 節點傳送。 |
| 轉場（`Transition.1`） | 近似 | 近似 | 疊化（`SMPTE_Dissolve`）、具名轉場（`Custom_Transition`）與邊緣淡變會在相鄰片段之間或片段邊緣傳送。 |
| 固定速度、倒轉與定格（`LinearTimeWarp.1`、`FreezeFrame.1`） | 近似 | 支援 | 固定速度、倒轉與定格畫面會透過標準 OTIO 時間特效傳送。 |
| 產生器（`GeneratorReference.1`） | 近似 | 近似 | 純色（`kdenlive:SolidColor`）、SMPTE 色條（`SMPTEBars`）、白噪音（`WhiteNoise`）與 Shrimply 文字（`shrimply:Text`）支援雙向傳送。 |
| 片段與時間軸標記（`Marker.2`） | 近似 | 近似 | 片段標記會附加到片段上；時間軸註解會作為帶有顏色名稱的堆疊層級標記傳送。 |
| Shrimply 片段中繼資料 | 近似 | 近似 | 靜態不透明度、混合模式、增益、聲道平衡與串流索引透過 `metadata.shrimply` 完整來回轉換。 |
| 變形、裁切、關鍵影格、影片／音訊特效與字幕 | 不匯入 | 不匯出 | 略過；如需特效與關鍵影格，請使用 [Final Cut Pro XML](final-cut-pro.md)、[Kdenlive](kdenlive.md) 或 [FCP7 XML](premiere.md)。 |
| OTIO 封裝檔（`.otioz`、`.otiod`） | 不匯入 | 不匯出 | 僅支援搭配獨立本機媒體的純 `.otio` 檔案。 |
