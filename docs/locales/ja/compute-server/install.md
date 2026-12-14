# コンピュートサーバーのインストール

Shrimply の推論ワークロード（音声、OCR、セグメンテーション、3D トラッキング、ビデオ生成）をローカルまたはリモートの Linux マシン上で実行します。

## Docker Compose での実行

x86-64 Linux 環境に Compose 対応の Docker をインストールしてください。GPU アクセスには、NVIDIA Container Toolkit および [Docker Compose 2.30.0 以降](https://docs.docker.com/reference/compose-file/container-spec/#gpus)が必要です。

[`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml) を専用のディレクトリに保存します。

```docker-compose
name: server

services:
  server:
    image: ghcr.io/soirihiroka/shrimply-compute:${SHRIMPLY_SERVER_TAG:-dev}
    gpus: all
    network_mode: host
    volumes:
      - ./.docker/huggingface:/root/.cache/huggingface
      - ./.docker/pneuma/models:/app/models
    healthcheck:
      test: curl -fso /dev/null http://localhost:8787/
      interval: 10s
      timeout: 3s
      retries: 3
      start_period: 5m
```

サーバーを起動します。

```console
$ docker compose up -d
```

モデルは初回使用時にダウンロードされます。Compose は Hugging Face のキャッシュを `compose.yaml` と同じ階層の `.docker/huggingface` に保持します。ローカルの声質変換モデル（`.safetensors` または `.pth`）は `.docker/pneuma/models` に配置します。

### GPU と CPU

Compose はデフォルトで **CUDA 12.6** イメージを使用します。Turing 以降の NVIDIA GPU と互換性のあるドライバー環境で **CUDA 13.0** を使用するには、次のように実行します。

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

CPU のみで使用する場合は、`compose.yaml` から `gpus: all` を削除してください。ビデオ生成と VGGT-SLAM カメラトラッキングには CUDA が必要ですが、音声、OCR、セグメンテーション、COLMAP トラッキングは CPU で実行できます。

## Shrimply の接続

**設定 → サーバー → 推論サーバー** で `http://127.0.0.1:8787` またはリモートホストの URL を追加し、**コンピュート** でデバイスを選択してください。

Compose はホストネットワークを使用します。コンピュート API には組み込みの認証機能がないため、信頼できるクライアントからのアクセスのみに制限してください。

リクエストのライフサイクル、機能、制限については[仕組み](index.md)を、AGPL およびモデルの重みに関する利用規約については[ライセンス](licenses.md)を参照してください。
