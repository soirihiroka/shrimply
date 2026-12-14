# 仕組み

コンピュートサーバー（`compute-server/src/main.py`）は、MessagePack ペイロードとストリームイベント（`queued`、`progress`、`result`、`error`、プロトコル 4.1）を使用して、HTTP 経由でエディタープロセス外で機械学習およびビジョンワークロードを実行します。

## エンドポイント

| エンドポイント | 用途 | デバイス |
| --- | --- | --- |
| `GET /` | サーバーステータス、プロトコルバージョン、機能、Torch デバイス、および負荷 | — |
| `GET /tts/models`, `/pneuma/models`, `/video-generation/models` | 利用可能なモデルカタログ | — |
| `PUT /compute/device?device=<id>` | アクティブなデバイスを選択（`cpu`、`cuda:0` など） | — |
| `PUT /compute/jobs/{job_id}/heartbeat`, `DELETE /compute/jobs/{job_id}` | ジョブのキープアライブおよびキャンセル（`Shrimply-Job-ID` UUID ヘッダーで照合） | — |
| `POST /transcriptions` | 音声文字起こし（Parakeet、Qwen3 ASR、Whisper、Distil-Whisper）。16 kHz セグメントインデックス | CUDA または CPU |
| `POST /speech` | 音声合成（Qwen3 TTS、IndexTTS 2 / 2.5）。WAV を返却 | CUDA または CPU |
| `POST /pneuma/conversions` | 声質変換（Pneuma、ローカルの `.safetensors`/`.pth` 重み）。WAV を返却 | CUDA または CPU |
| `POST /ocr` | 1 枚の PNG からのプレビューテキスト認識（`PP-OCRv6-small`） | CUDA または CPU |
| `POST /sam2/analyses` | フレームアーカイブからのビデオセグメンテーション（SAM 2.1） | CUDA または CPU |
| `POST /3dtracking/analyses` | フレームアーカイブからの 3D カメラトラッキング（COLMAP、VGGT-SLAM） | COLMAP: CUDA/CPU; VGGT-SLAM: CUDA |
| `POST /video-generations` | ビデオ生成（MiniMax H3、Wan 2.1 / 2.2） | CUDA のみ |

## メディア形式と制限

オーディオエンドポイントは、エンコード済みオーディオ（`{kind: "encoded", data: <bytes>}`、PyAV/FFmpeg でデコード）またはインターリーブされたリトルエンディアン float32 PCM（`{kind: "pcm", data: <bytes>, sample_rate, channels}`）を受け付けます。画像は Pillow のラスターデコーダーを使用します（EXIF に従って RGB に転置されます。EPS、PDF、PSD、WMF は拒否されます）。

- **オーディオ:** デコード後上限 512 MiB。文字起こしのアップロード上限 512 MiB。TTS（参照音声最大 15 秒）および声質変換のアップロード上限 64 MiB。
- **OCR:** 最大 64 MiB、35,389,440 ピクセルまでの PNG。
- **ビデオ生成:** 参照アイテムあたり 256 MiB、メディア合計 512 MiB。
- **フレームアーカイブ:** アーカイブ最大 8 GiB（SAM 2: 1024×1024 フレーム、16 MiB/フレーム。3D トラッキング: 64 MiB/JPEG フレーム）。

AGPL およびモデルの重みに関する利用規約については、[ライセンス](licenses.md)を参照してください。
