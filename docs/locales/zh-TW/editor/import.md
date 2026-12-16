# 匯入

在桌面平台上，選擇**開啟專案**並選取專案或時間軸檔案，然後選擇要儲存轉換後 `.shrimp` 專案的位置。繼續之前，請檢查匯入警告並將轉換後的剪輯結果與原始專案進行比對。

## 支援的專案格式

| 編輯器或格式 | 檔案 |
| --- | --- |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`、Final Cut Pro 7 XML（`.xml`） |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`、`.fcpxmld`（`Info.fcpxml`）、Final Cut Pro 7 XML（`.xml`） |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`、`.drt`、`.otio`、`.fcpxml`、`.xml` |
| Sony / MAGIX VEGAS Pro | `.veg` |

若檔案選擇器將 `.fcpxmld` 套件顯示為資料夾，請開啟其中的 `Info.fcpxml`。

## 匯入時的媒體處理

請確保所參照的媒體維持在來源時間軸所指定的路徑上。儲存匯入的專案時，會將重新封裝（remux）後的 MKV 與 WebM 媒體作為 MP4 寫入至新 `.shrimp` 檔案旁。共用同一來源的片段會共用單一 MP4。請在匯入前重新連結遺失的 MKV 或 WebM 檔案。其他遺失的檔案則會保留連結，以便之後在 Shrimply 中重新連結。

若要從終端機算繪已匯入的時間軸，請先在編輯器中開啟並將其儲存為 `.shrimp`。請參閱 [CLI](cli.md#render-a-project)。

## VEGAS Pro

開啟原始 `.veg` 檔案，並保留媒體的相對路徑。Shrimply 會匯入軌道、剪接點、來源素材的入點與出點及群組，並將標記轉為註解。請檢查播放速度與淡入淡出效果。匯入前，請在 VEGAS 中算繪要保留的標題、產生的媒體、巢狀專案與特效。
