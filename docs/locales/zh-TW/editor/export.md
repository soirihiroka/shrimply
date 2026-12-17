# 匯出

點選標題列中的**匯出**（<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>），即可將時間軸算圖為影片、動畫、音訊或字幕檔案。

## 可編輯的時間軸

在桌面版的**匯出 → 檔案類型**選擇時間軸格式。請將來源檔案與時間軸一起保存，移動後需重新連結。

匯出剪輯與本機媒體連結。不含效果、標題、字幕和巢狀序列。

- **Final Cut Pro 7 XML** (`.xml`) — Adobe Premiere Pro, DaVinci Resolve
- **Final Cut Pro XML** (`.fcpxml`) — Final Cut Pro
- **OpenTimelineIO** (`.otio`) — DaVinci Resolve, Kdenlive
- **CMX 3600 EDL** (`.edl`) — 僅匯出畫面剪輯。請只啟用一條視訊軌。不含音訊和效果。

<span id="export-types"></span>

## 影片與動畫

除了 GIF、Animated PNG、PNG、QuickTime Animation 與 FFV1 之外，所有影片編解碼器皆要求畫布寬度與高度為偶數（可被 2 整除）。

| 影片編解碼器 | 容器 | 硬體編碼器 | 透明通道 |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC（Linux 與 Windows）、VA-API（Linux 上的 AMD 與 Intel）、VideoToolbox（macOS）、MediaCodec（Android）、WebCodecs（網頁） | 無 |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC（Linux 與 Windows）、WebCodecs（網頁） | 無 |
| VP8 | MKV, WebM, AVI | CPU（以及支援環境中的 WebCodecs） | MKV 與 WebM（桌面版） |
| VP9 | MP4, MKV, WebM, AVI | CPU（以及支援環境中的 WebCodecs） | MKV 與 WebM（桌面版） |
| ProRes | MOV, MKV, AVI | 僅限 CPU | 4444 與 4444 XQ 設定檔 |
| PNG | MOV, MKV, AVI | 僅限 CPU | 有 |
| QuickTime Animation | MOV | 僅限 CPU | 有 |
| FFV1 | MP4, MOV, MKV, AVI | 僅限 CPU | 有 |
| Animated PNG | APNG | 僅限 CPU | 有 |
| GIF | GIF | 僅限 CPU | 背景 Alpha 低於 `128` |

桌面版也為 H.264、H.265 與 AV1 提供 CPU 後備編碼器；當裝置提供支援時，Android 也可回退至軟體 MediaCodec 編碼器。在[網頁編輯器](web.md)中，匯出對話方塊會在編碼前先依瀏覽器的 WebCodecs 能力驗證解析度與影格率。

### 單一影格匯出

若要在不開啟匯出對話方塊的情況下擷取目前播放頭位置的靜態 PNG 圖片，請在時間軸上的影片片段或影片軌道上按右鍵，然後選擇**複製影格**或**儲存影格…**。

## 音訊

若要直接匯出選取的音訊片段，請在時間軸上對其按右鍵並選擇**匯出音訊…**，或在主要的**匯出**對話方塊中選擇純音訊格式：

| 音訊編解碼器 | 獨立音訊檔案 | 影片容器 |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | 無 | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | 無 | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

## 字幕與純文字

影片容器可直接內嵌字幕串流（MP4/MOV 中為 `MOV_TEXT`、WebM 中為 `WebVTT`、MKV 中為 `SubRip`），或者您也可以匯出獨立的字幕檔案：

| 格式或選項 | 輸出內容 |
| --- | --- |
| YTT | YouTube 樣式、位置配置、注音標示（ruby）與定時文字片段。 |
| ASS | 樣式、位置配置、旋轉與定時顯示（垂直文字會轉為水平文字）。 |
| WebVTT | 強調樣式、注音標示、提示內計時、受支援的 CSS 與位置配置（旋轉文字會轉為水平文字）。 |
| SRT | 文字與強調樣式（注音標示會轉為 `base (annotation)`）。 |
| TXT | 包含換行且各提示之間以空白行分隔的純文字。 |
| 軌道 | 將已啟用的軌道合併為單一檔案，或依軌道分別匯出 `name-track-N.ext`（空白提示會被略過）。 |

<span id="command-line-rendering"></span>
若要進行無頭終端機算圖，請參閱 [CLI](cli.md#render-a-project)。
