# プロジェクトサーバーのインストール

## Docker で実行する

認証情報を含む `project-server.env` を作成します（このアカウントはサーバー上のすべてのプロジェクトにアクセスできます）。

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

`project-server.env` と同じ場所に `compose.yaml` を保存し、`docker compose up -d` で起動します。

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:dev
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

これにより、ローカル使用またはリバースプロキシ向けに `127.0.0.1:27486` へバインドされます。DNS-SD 検出を伴う直接 LAN アクセスの場合は、`ports` を `network_mode: host` に置き換え、Docker がコンテナ ID を報告しないよう `SHRIMPLY_PROJECT_SERVER_NAME` を設定してください。

## ストレージ

サーバーは `/data/projects.sqlite`（メタデータと埋め込みテキスト）と、それに隣接する `/data/projects.sqlite.blobs/`（コンテンツアドレス指定メディア、データベースパスに `.blobs` を付加して生成）を保存します。

名前付きボリュームの代わりにホストディレクトリをバインドマウントする場合は、コンテナの UID/GID `10001` で書き込み可能にして（例：`sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`）、`/data` にマウントします（必要に応じて 2 つ目のディスクを `/data/projects.sqlite.blobs` にマウントすることもできます）。両方のパスをまとめてバックアップまたは移動する前には、サーバーを停止してください。

## 設定

### 環境変数

| 変数 | 必須 | デフォルト | 説明 |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | はい | — | サインイン用ユーザー名（空不可、`:` 不可）。 |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | はい | — | サインイン用パスワード（空不可）。 |
| `SHRIMPLY_PROJECT_SERVER_NAME` | いいえ | ホスト名 | `GET /v1`、カタログ、および LAN 検出用の表示名（最大 80 文字）。 |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | いいえ | 有効（非ループバック） | `0` に設定すると LAN DNS-SD（`_shrimply._tcp.local.`）を無効にします。 |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | いいえ | 無効 | リモート再起動・アップグレード用の `packaging/project-server-maintenance.py` からの Unix ソケットパス。 |
| `SHRIMPLY_BUILD_GIT_HASH` | いいえ | — | `GET /v1` および `--build-info` で報告される 40 文字のコミット SHA（リモートメンテナンスに必須）。 |

### CLI 引数

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- `LISTEN_ADDRESS` のデフォルトは `0.0.0.0:27486` です。
- Docker での `DATABASE_PATH` のデフォルトは `/data/projects.sqlite` です。
- `--version` および `--build-info` はバージョンとプロトコルのメタデータを出力して終了します。

## Shrimply から接続する

1. **設定 → サーバー → プロジェクトサーバー**でサーバー URL（例：`http://127.0.0.1:27486`）を追加してサインインします（または `shrimply project login` を使用します）。ホスト名のみを指定した場合は最初に HTTPS が試行され、次にポート `27486` の HTTP が試行されます。
2. ランチャーから[共有プロジェクトの作成または開く](index.md#shared-projects)を行います。

リバースプロキシの背後で運用する場合は、HTTPS を終端し、`GET /v1`、`/shrimply.project.v4.ProjectSignIn/*`、および `/shrimply.project.v4.ProjectService/*` を平文の HTTP/2 で転送してください（URL パスのプレフィックスはすべて取り除きます）。

## リモート再起動とアップグレード

Linux の Docker Compose ホスト上で、メンテナンスマネージャーを実行します。

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

ソケットファイル自体ではなく `./project-server-maintenance:/maintenance` をコンテナにバインドマウントし、`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` を設定してください。リバースプロキシを使用する場合は `/shrimply.project.maintenance.v1.ProjectMaintenance/*` も転送してください。

| オプション | デフォルト | 説明 |
| --- | --- | --- |
| `--compose-file` | 必須 | `compose.yaml` へのパス。 |
| `--socket` | 必須 | Unix ソケットのホスト側パス。 |
| `--service` | `shrimply-project-server` | Compose サービス名。 |
| `--server-uid` | `10001` | ソケットへの接続が許可されるホスト UID。 |
| `--pull` | 無効 | 5 分ごとにレジストリをポーリングしてアップグレードを確認します（無効の場合は 15 秒ごとにローカルイメージを確認して再起動します）。 |
