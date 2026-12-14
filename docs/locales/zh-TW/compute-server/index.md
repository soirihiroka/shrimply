# 運作原理

運算伺服器（`compute-server/src/main.py`）透過 HTTP 在編輯器程序之外執行機器學習與電腦視覺工作負載，使用 MessagePack 酬載與串流事件（`queued`、`progress`、`result`、`error`；協定版本 4.1）。

## 端點

| 端點 | 用途 | 裝置 |
| --- | --- | --- |
| `GET /` | 伺服器狀態、協定版本、功能、Torch 裝置與負載 | — |
| `GET /tts/models`, `/pneuma/models`, `/video-generation/models` | 可用模型目錄 | — |
| `PUT /compute/device?device=<id>` | 選取使用中的裝置（`cpu`、`cuda:0` 等） | — |
| `PUT /compute/jobs/{job_id}/heartbeat`, `DELETE /compute/jobs/{job_id}` | 工作保活與取消（透過 `Shrimply-Job-ID` UUID 標頭對應） | — |
| `POST /transcriptions` | 語音轉文字（Parakeet、Qwen3 ASR、Whisper、Distil-Whisper）；16 kHz 分段索引 | CUDA 或 CPU |
| `POST /speech` | 文字轉語音（Qwen3 TTS、IndexTTS 2 / 2.5）；回傳 WAV | CUDA 或 CPU |
| `POST /pneuma/conversions` | 語音轉換（Pneuma、本機 `.safetensors`/`.pth` 權重）；回傳 WAV | CUDA 或 CPU |
| `POST /ocr` | 從單張 PNG 進行預覽文字辨識（`PP-OCRv6-small`） | CUDA 或 CPU |
| `POST /sam2/analyses` | 從影格封存檔進行影片分割（SAM 2.1） | CUDA 或 CPU |
| `POST /3dtracking/analyses` | 從影格封存檔進行 3D 攝影機追蹤（COLMAP、VGGT-SLAM） | COLMAP：CUDA/CPU；VGGT-SLAM：CUDA |
| `POST /video-generations` | 影片生成（MiniMax H3、Wan 2.1 / 2.2） | 僅限 CUDA |

## 媒體格式與限制

音訊端點接受編碼音訊（`{kind: "encoded", data: <bytes>}`，透過 PyAV/FFmpeg 解碼）或交錯式小端序 float32 PCM（`{kind: "pcm", data: <bytes>, sample_rate, channels}`）。影像使用 Pillow 點陣解碼器（依 EXIF 轉置為 RGB；拒絕 EPS、PDF、PSD 與 WMF）。

- **音訊：** 解碼後上限為 512 MiB；語音轉錄上傳上限為 512 MiB；文字轉語音（參考音訊最長 15 秒）與語音轉換上傳上限為 64 MiB。
- **OCR：** PNG 上限為 64 MiB 且不超過 35,389,440 像素。
- **影片生成：** 每個參考項目上限為 256 MiB，媒體合計上限為 512 MiB。
- **影格封存檔：** 封存檔上限為 8 GiB（SAM 2：1024×1024 影格，每影格上限 16 MiB；3D 追蹤：每張 JPEG 影格上限 64 MiB）。

關於 AGPL 與模型權重條款，請參閱[授權條款](licenses.md)。
