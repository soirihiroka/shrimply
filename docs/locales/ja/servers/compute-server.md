# コンピュートサーバー

ローカルまたはリモートの x86-64 Linux マシン上で、Shrimply の音声、OCR、
動画セグメンテーション、3D カメラトラッキング、動画生成モデルを実行します。
エディター UI では、コンピュートサーバーは **設定 → サーバー → 推論サーバー**
に表示されます。

## Docker Compose での実行

x86-64 Linux に Docker と Compose をインストールします。GPU アクセラレーションには
NVIDIA Container Toolkit と
[Docker Compose 2.30.0 以降](https://docs.docker.com/reference/compose-file/container-spec/#gpus)
が必要です。

[`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
を専用ディレクトリに保存します。

```docker-compose
name: server

services:
  server:
    image: ghcr.io/soirihiroka/shrimply-compute:${SHRIMPLY_SERVER_TAG:-tumbleweed}
    gpus: all
    network_mode: host
    environment:
      SHRIMPLY_SERVER_PORT: ${SHRIMPLY_SERVER_PORT:-27487}
    volumes:
      - ./.docker/huggingface:/root/.cache/huggingface
      - ./.docker/pneuma/models:/app/models
    healthcheck:
      test: curl -fso /dev/null http://localhost:$${SHRIMPLY_SERVER_PORT}/
      interval: 10s
      timeout: 3s
      retries: 3
      start_period: 5m
```

コンテナを起動します。

```console
$ docker compose up -d
```

モデルは初回使用時に `compose.yaml` と同じ階層の `.docker/huggingface` に
ダウンロードされます。ローカルの Pneuma 声質変換ウェイト（`.safetensors` または
`.pth`）は `.docker/pneuma/models` に配置してください。

### GPU と CPU イメージ

- - デフォルトのイメージは CUDA 12.6 です（`tumbleweed`、Dev チャンネルの場合は `dev`）。
- CUDA 13.0（対応ドライバーを備えた Turing 以降の NVIDIA GPU 向け）：

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- `compose.yaml` から `gpus: all` を削除してください。音声、OCR、SAM 2
  セグメンテーション、COLMAP カメラトラッキングは CPU で動作します。動画生成と
  VGGT-SLAM には CUDA が必要です。

## Shrimply の接続

1. **設定 → サーバー → 推論サーバー** を開き、`http://127.0.0.1:27487`
   （またはリモートホストの URL）を追加します。
2. **コンピュート** でアクティブなデバイス（`cuda:0`、`cpu` など）を選択します。

Compose はホストネットワークを使用しており、サーバーには組み込み認証がありません。
ポート `27487` は信頼できるクライアントのみに制限するか、認証付きプロキシの背後に
配置してください。

## 対応ワークロード

エディターでの各ツールの使い方は[ローカル AI](../editor/integrations/local-ai.md)を、
AGPLv3 およびモデルウェイトの条件については
[ライセンス](../licenses.md#compute-server-and-model-weights)を参照してください。

| エディターツール | モデル | デバイス |
| --- | --- | --- |
| 文字起こし（音声認識キャプション） | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA または CPU |
| テキスト読み上げと音声生成 | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA または CPU |
| ボイスチェンジ・オーディオモディファイア | Pneuma（ローカルの `.safetensors` / `.pth` ウェイト） | CUDA または CPU |
| 一時停止プレビューでのテキスト選択（OCR） | PP-OCRv6-small | CUDA または CPU |
| Segment Anything 2 ラスターモディファイア | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA または CPU |
| 3D クリップ上の 3D カメラトラッキング | COLMAP（CUDA または CPU）、VGGT-SLAM（CUDA のみ） | CUDA または CPU |
| 動画生成クリップ | MiniMax H3, Wan 2.1 / 2.2 | CUDA のみ |
