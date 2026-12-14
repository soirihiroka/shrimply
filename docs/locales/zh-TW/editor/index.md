# 編輯

建立專案、設定畫布大小與影格率，然後將媒體新增至時間軸。

## 工作區

**預覽**會顯示編輯結果。**時間軸**用於排列片段。選取片段即可在**檢查器**中變更其設定。

## 軌道

| 軌道 | 內容 |
| --- | --- |
| 影片 | 影片素材、圖片、文字以及產生的視覺效果。上方軌道會繪製於下方軌道之上。 |
| 音訊 | 音效、錄音以及產生的語音。 |
| 字幕 | 可算圖或[個別匯出](#captions-and-plain-text)的定時字幕。 |
| 註解 | 不會出現在預覽與匯出結果中的時間軸備註。 |

## 時間軸編輯

- 拖曳片段即可移動；拖曳邊緣即可修剪。
- 按 <kbd>S</kbd> 鍵可在播放頭位置分割片段，或按 <kbd>Q</kbd> 鍵進行波紋修剪。
- 使用**群組**可將相關片段一起移動，或使用**摺疊序列**將它們巢狀收合在時間軸上。

## 媒體與支援格式

將播放頭移至想要的開始時間，選取目標軌道，然後按一下該軌道控制列中的 <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="新增"> **新增**，並選擇 <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/document-open-symbolic.svg" alt="匯入"> **匯入媒體…**或**匯入字幕…**，也可以直接將檔案拖曳到時間軸上。若同時選取了多個該類型的軌道，檔案將會加入至所有選取的軌道。

影片與音訊檔案只能匯入至影片或音訊軌道。WebVTT 檔案只能匯入至字幕軌道。匯入 MKV 與 WebM 時，系統會先徵求確認，再於來源檔案所在的目錄中無損重新封裝為 MP4。既有的 MP4 檔案絕不會被覆寫。時間軸會使用新的 MP4 檔案，且在匯入成功後，對話方塊會詢問要保留或刪除原始檔案（預設為保留；若取消或失敗則絕不會刪除原始檔案）。

### 支援格式

| 類型 | 格式 |
| --- | --- |
| 時間軸影片容器 | MP4 與 MOV |
| 需要重新封裝的影片輸入 | MKV 與 WebM。Shrimply 會將壓縮串流複製到 MP4 容器中並插入該檔案。若包含不相容的編解碼器、附件或補充封包資料（例如 VP9 WebM 的透明通道），匯入將會失敗。 |
| 影片編解碼器 | H.264/AVC、H.265/HEVC、AV1、VP8、VP9，以及目前啟用之 GPU 後端的 FFmpeg 硬體解碼器所支援的其他編解碼器 |
| 相機 RAW（選用附加元件） | 透過[非自由編解碼器](integrations/nonfree-codecs.md)支援 Blackmagic RAW（`.braw`）與 RED（`.r3d`） |
| 圖片與文件 | JPEG、JPEG XL、PNG、WebP、HEIC/HEIF、AVIF、TIFF、BMP、GIF、SVG 與 PDF |
| 音訊 | AAC、AIFF、ALAC、FLAC、M4A、MP3、Ogg、Opus 與 WAV |
| 字幕 | WebVTT |
| 圖層影像 | PSD 與 Krita |
| 3D 內容 | OBJ、GLB 與 PLY |
| 外部與程序化場景 | [Blender](integrations/blender.md)、[Manim](integrations/manim.md) 與 [Ebi](#ebi-clips) |

影片播放與解碼需要受支援的 GPU。請參閱[平台需求](install.md)。若要從其他剪輯軟體轉換現有時間軸，請參閱[匯入](import.md)。

### Ebi 片段

將 `.ebi` 檔案拖曳至影片軌道（亦接受舊版的 `.sanim` 副檔名）。儲存腳本、匯入的模組或資料檔案時，片段將會自動重新整理。若動畫變長，請延長時間軸上的片段長度。透過 [`reflect(...)`](../ebi/variables.md#reflected-inputs) 公開的數值會顯示在檢查器中。

在 CLI 中，可使用 `shrimply ebi get --help` 與 `shrimply ebi set --help` 來檢視或變更反映的參數。

### 建立與錄製媒體

- **建立媒體：**在軌道上的空白位置使用**新增**。新項目會在下一個片段之前停止。語音合成與影片生成需要[運算伺服器](../compute-server/install.md)。
- **螢幕錄製：**在影片軌道上會開啟系統擷取選擇器，並於該軌道的下一個片段之前停止錄製。
- **麥克風：**在音訊軌道上會從預設輸入裝置進行錄音。

錄製期間播放會持續前進，而錄製完成的片段會從原本的播放頭位置開始放置。

## 修改器、關鍵影格與轉場

修改器會由上往下依序執行。選取片段即可在檢查器中檢視可用的修改器。使用**貼上修改器**可將已複製的修改器堆疊套用至另一個片段。

- **關鍵影格與動畫：**在播放頭位置新增關鍵影格，然後使用關鍵影格圖表調整時間軸位置與緩動曲線。若要製作程序化動畫，請使用[屬性運算式](../ebi/expressions.md)。
- **播放：**使用**選項 → 播放 → 影格率**來限制視覺片段及其關鍵影格屬性的更新頻率。選擇**原生**則會使用來源原本的更新節奏。此限制會套用於預覽與匯出，且關鍵影格圖表會保留原有的時間軸計時。在支援的情況下，播放面板也提供速度與重複播放選項。
- **影片修改器：**向量修改器作用於路徑，而點陣修改器作用於像素。在兩者之間進行轉換的修改器會改變其後可接續使用的修改器類型。
- **轉場：**從影片或音訊片段的**左上角**或**右上角**向內拖曳可新增淡入或淡出，拖曳內側控制點即可調整長度。若要在兩個片段之間新增轉場，請按一下同一軌道上兩片段相接處的**剪接點上方**（請先清除個別的邊緣淡入淡出），拖曳任一外側控制點即可調整大小，或按一下轉場以在檢查器中編輯設定。

## 匯出

<span id="export-types"></span>

### 影片與動畫

| 影片編解碼器 | 檔案類型 | 硬體編碼器 | 透明通道 |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC（Linux 與 Windows）、VA-API（Linux 上的 AMD 與 Intel）、VideoToolbox（macOS）、MediaCodec（Android） | 無 |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC（Linux 與 Windows） | 無 |
| VP8 | MKV, WebM, AVI | 僅限 CPU | MKV 與 WebM |
| VP9 | MP4, MKV, WebM, AVI | 僅限 CPU | MKV 與 WebM |
| ProRes | MOV, MKV, AVI | 僅限 CPU | 4444 與 4444 XQ 設定檔 |
| PNG | MOV, MKV, AVI | 僅限 CPU | 有 |
| QuickTime Animation | MOV | 僅限 CPU | 有 |
| FFV1 | MP4, MOV, MKV, AVI | 僅限 CPU | 有 |
| Animated PNG | APNG | 僅限 CPU | 有 |
| GIF | GIF | 僅限 CPU | 背景 Alpha 低於 128 |

編碼器的可用性取決於您的組建版本與裝置。H.264、H.265 與 AV1 亦提供軟體編碼器。當裝置支援時，Android 也可針對 H.264 與 H.265 使用軟體 MediaCodec 編碼器。

### 音訊

| 音訊編解碼器 | 獨立音訊檔案 | 影片容器 |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | 無 | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | 無 | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

### 字幕與純文字

| 格式或選項 | 輸出內容 |
| --- | --- |
| **YTT** | YouTube 樣式、位置配置、注音標示（ruby）與定時文字片段。 |
| **ASS** | 樣式、位置配置、旋轉與定時顯示。垂直文字會轉為水平文字。 |
| **WebVTT** | 強調樣式、注音標示、提示內計時、受支援的 CSS 與位置配置。旋轉文字會轉為水平文字。 |
| **SRT** | 文字與強調樣式。注音標示會轉為 `base (annotation)` 格式。 |
| **TXT** | 包含換行的字幕文字，各字幕之間以空白行分隔。 |
| **軌道** | 合併已啟用的軌道，或依軌道分別匯出為 `name-track-N.extension`。空白字幕將會略過。 |

<span id="command-line-rendering"></span>
若要進行無頭終端機算圖，請參閱 [CLI](cli.md#render-a-project)。
