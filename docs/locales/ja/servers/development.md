# サーバー開発

リポジトリルートから `Makefile` 経由でどちらのサーバーも実行・検証できるほか、
Docker でローカルのコンテナイメージをビルドできます。

## プロジェクトサーバー

### ソースから実行する

シェルで[サーバーの認証情報](project-server.md#run-with-docker-compose)を
エクスポートして実行します。

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server` は `127.0.0.1:27486` にバインドし（ループバックでは
LAN 検出が無効）、`target/project-server-dev.sqlite` および
`target/project-server-dev.sqlite.blobs/` にデータを書き込みます。

### Docker イメージをビルドする

プロジェクトサーバーは `project-server/` 配下に独自の Cargo ワークスペースと
ロックファイルを持ちます。リポジトリルートからビルドしてください。

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

`SHRIMPLY_BUILD_GIT_HASH` を渡すと `--build-info` と `GET /v1` に反映され、
[リモートメンテナンス](project-server.md#remote-restart-and-upgrade)で
ステージング済みビルドを検証できるようになります。

## コンピュートサーバー

### ソースから実行する

Python 3.14 と `uv` が必要です。リポジトリルートから実行します。

```console
$ make dev-compute-server
$ make compute-server-check
```

### Docker イメージをビルドする

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

CUDA 13.0 バリアントをビルドするには `--build-arg CUDA_VERSION=13.0` を渡します。
