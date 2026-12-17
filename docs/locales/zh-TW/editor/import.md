# 匯入

在桌面平台上，選擇**開啟專案**，選取來自其他影片剪輯軟體的專案或時間軸檔案，然後選擇轉換後 `.shrimp` 專案的儲存位置。繼續作業前，請檢視任何轉換警告，並將時間軸與原始剪輯內容進行比對。

## 支援的專案與時間軸格式

| 編輯器或格式 | 接受的檔案 |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`、Final Cut Pro 7 XML（`.xml`） |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`、`.fcpxmld`（`Info.fcpxml`）、Final Cut Pro 7 XML（`.xml`） |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`、`.drt`、`.otio`、`.fcpxml`、`.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

若您的檔案選擇器將 `.fcpxmld` 套件以資料夾方式開啟，請選取其中的 `Info.fcpxml`。

## 匯入時的媒體處理

請將參照的媒體保留於來源時間軸所記錄的路徑中（在不同電腦間移動專案時，請維持相同的相對資料夾結構）。儲存轉換後的專案時，系統會將參照的 MKV 與 WebM 來源無損重新封裝為 MP4 並存放在新的 `.shrimp` 檔案旁，參照相同來源的片段會共用單一 MP4。轉換前，請先在原始編輯器中重新連結遺失的 MKV 或 WebM 檔案；其他離線檔案會保留原本儲存的路徑，方便您在 Shrimply 中重新連結。

若要從終端機算繪已匯入的時間軸，請先在編輯器中開啟並將其儲存為 `.shrimp`；請參閱 [CLI](cli.md#render-a-project)。
