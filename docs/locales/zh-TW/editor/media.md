# 媒體

## 新增檔案與支援格式

將檔案拖曳至[時間軸](timeline.md)或媒體庫，或選取軌道並選擇**新增 → 匯入媒體…**（在字幕軌道上為**匯入字幕…**）。影片與音訊檔案會放置於影片或音訊軌道；WebVTT 檔案會放置於字幕軌道。

### 貼上媒體連結

在桌面版中，將連結貼到時間軸，選擇 **貼上文字** 或 **貼上媒體**。匯入的媒體會保留來源網址。YouTube 和 X 使用本機安裝的 [yt-dlp](https://github.com/yt-dlp/yt-dlp#update)，可透過安裝時使用的套件管理員更新。貼上 Pixabay 頁面連結後，請在瀏覽器中選擇要下載的檔案。

### MKV 與 WebM 重新封裝

開啟 `.mkv` 或 `.webm` 檔案時，會先詢問確認，再將其串流無損複製到同一資料夾中的新 `.mp4` 檔案（絕不覆寫現有的 `.mp4` 檔案）。插入後，對話方塊會詢問要保留還是刪除原始檔案；預設為保留，取消或失敗絕不會刪除原檔。包含不相容編解碼器、附件或 VP9 Alpha 封包的檔案無法重新封裝。

### 支援格式

| 類別 | 格式 |
| --- | --- |
| 時間軸影片容器 | MP4 與 MOV |
| 重新封裝影片輸入 | MKV 與 WebM（匯入時無損複製為 MP4） |
| 影片編解碼器 | H.264/AVC、H.265/HEVC、AV1、VP8、VP9 以及您的 GPU 後端 FFmpeg 硬體解碼器支援的編解碼器 |
| 相機 RAW（桌面版附加元件） | 透過[非自由編解碼器](integrations/nonfree-codecs.md)支援的 RED R3D（`.r3d`）與 Blackmagic RAW（`.braw`） |
| 圖片與文件 | JPEG、JPEG XL、PNG、WebP、HEIC/HEIF、AVIF、TIFF、BMP、GIF、SVG 與 PDF |
| 多圖層美術圖檔 | Photoshop（`.psd`）與 Krita（`.kra`，靜態或動畫） |
| 音訊 | AAC、AIFF、ALAC、FLAC、M4A、MP3、Ogg、Opus 與 WAV |
| 字幕 | WebVTT（`.vtt`） |
| 3D 內容 | OBJ、GLB、PLY 與 3D Gaussian Splatting |
| 程序化與外部場景 | [Ebi](#ebi-clips)（`.ebi` / `.sanim`）、[Blender](integrations/blender.md)（`.blend`）與 [Manim](integrations/manim.md)（`.py`） |

若要轉換其他影片剪輯軟體的專案，請參閱[匯入](import.md)。如需產生的語音、影片與音訊片段，請參閱[本機 AI](integrations/local-ai.md) 與 [Google AI](integrations/google-ai.md)。

## Krita 與多圖層圖片

PSD 與 `.kra` 片段會在檢查器中顯示各個圖層的可見性切換開關。動畫 `.kra` 檔案會使用 Krita 中儲存的影格率與播放範圍，包括最後一個影格：

- 在檢查器中開啟 **Krita → 模式**，即可在**影片**（播放賽璐珞手繪影格、不透明度關鍵影格與動畫自由變形遮罩）與**單一影格**（凍結儲存檔案時作用中的影格與變形遮罩，同時保留片段長度與圖層開關）之間切換。
- Krita 音訊連結會被略過（請將配樂檔案個別匯入音訊軌道）。不支援彎曲（warp）、框架（cage）、液化（liquify）與網格（mesh）遮罩。

## Ebi 片段

將 `.ebi` 檔案拖曳至影片軌道，或從**媒體庫 → + → 新增 Ebi 檔案**建立內嵌腳本（舊版 `.sanim` 檔案也能使用）。儲存腳本、匯入的模組或資料檔案時會自動重新載入片段：

- 使用 [`reflect(...)`](../ebi/variables.md#reflected-inputs) 宣告的值會在檢查器的「效果」中顯示為控制項，而 `export` / `sig` 值則會在 Signals 下跨片段連線（或透過 `shrimply ebi get` 與 `shrimply ebi set` 操作）。
- 在檢查器中切換至**來源**以編輯腳本（並切換**預覽**以播放獨立場景），或開啟[示波器](index.md#scopes-and-audio-monitor)以檢視即時 Ebi 元素樹並在畫布上選取元素。
- 具名的 [`wait_until("cue", at=...)`](../ebi/animation.md#sync-with-narration) 提示點會沿著片段下緣顯示。在時間軸上水平拖曳提示標記（或在檢查器中編輯其時間戳記），即可將暫停重新對齊至旁白，而不會移動後續提示點。

## 3D 內容

將 `.obj`、`.glb`、`.ply` 或 3D Gaussian Splatting 檔案匯入影片軌道，或透過**新增 → 新增片段… → 3D 場景**建立空白場景。在 `.obj` 場景中，可透過 [3D 場景修改器](effects.md#modifier-catalog)新增燈光、地面平面與 3D 基本幾何體。若要讓 3D 攝影機與其他軌道上的實拍素材相符，請參閱 [3D 攝影機追蹤](integrations/local-ai.md#segmentation-tracking-and-ocr)。

## 字幕

新增字幕軌道並拖入 `.vtt` 檔案（**新增 → 匯入字幕…**）、手動建立提示，或使用[本機 AI 語音轉文字](integrations/local-ai.md#speech-and-voice)轉錄音訊軌道：

- 選取字幕片段以在**文字**中編輯其內容與書寫方向（水平、垂直 RTL、垂直 LTR、旋轉 LTR、旋轉 RTL）。
- 在**效果**中切換單一片段的版面與外觀覆寫（字型、縮放比例、文字／背景色彩與邊緣樣式）。
- 在**設定 → 外觀**中設定專案層級的字幕字型大小與背景、在**軌道**中設定軌道語言標籤，並在[匯出](export.md#captions-and-plain-text)中設定字幕輸出選項。
