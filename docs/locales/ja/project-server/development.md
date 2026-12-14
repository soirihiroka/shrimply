# プロジェクトサーバーの開発

## ソースから実行する

シェルで[サーバー認証情報](install.md#run-with-docker)をエクスポートし、リポジトリのルートから以下を実行してください。

```console
$ make dev-project-server
```

サーバーは `127.0.0.1:27486` にバインドされ（ループバック上では LAN 検出が無効になります）、データを `target/project-server-dev.sqlite` および `target/project-server-dev.sqlite.blobs/` に保存します。プロトコル 6 のプロジェクトには新しいストレージボリュームを使用してください。Rust サーバーのリントを実行するには、`make project-server-check` を実行します。

## Docker イメージをビルドする

リポジトリのルートからコンテナをビルドします。このサーバーは `project-server/` 配下に独自の Cargo ワークスペースとロックファイルを使用しています。

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

`SHRIMPLY_BUILD_GIT_HASH` を渡すと `--build-info` と `GET /v1` に反映されるため、リモートメンテナンスでステージングされたビルドを検証できます。[Compose ファイルまたは Docker コマンド](install.md#run-with-docker)では、イメージとして `shrimply-project:local` を指定してください。
