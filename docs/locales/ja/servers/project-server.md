# プロジェクトサーバー

ローカルまたはリモートマシン上で、Shrimply の共有プロジェクト、リビジョン履歴、
同期メディア、ライブキャプチャセッションをホストします（デフォルトポート `27486`）。

## Docker Compose での実行

認証情報を記載した `project-server.env` を作成します（このアカウントは
サーバー上のすべてのプロジェクトにアクセスできます）。

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

`project-server.env` と同じディレクトリに `compose.yaml` を保存し、
`docker compose up -d` でコンテナを起動します。

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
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

この設定ではローカルアクセスまたはリバースプロキシ向けに `127.0.0.1:27486` に
バインドします。自動 DNS-SD 検出による直接 LAN アクセスを行う場合は、`ports` を
`network_mode: host` に置き換え、Docker がコンテナ ID を公開しないよう
`SHRIMPLY_PROJECT_SERVER_NAME` を設定してください。

## Shrimply の接続

1. **設定 → サーバー → プロジェクトサーバー** を開き、サーバー URL
   （`http://127.0.0.1:27486` など）を追加してサインインするか、
   [CLI](../editor/cli.md) から `shrimply project login` を実行します。
   スキームなしのホスト名は最初に HTTPS を試し、次にポート `27486` の HTTP を
   試みます。
2. 新しいプロジェクトを作成するときに **保存場所** でサーバーを選択するか、
   ランチャーから既存の共有プロジェクトを開きます。

リバースプロキシの背後で運用する場合は HTTPS を終端し、URL パスプレフィックスを
取り除いたうえで `GET /v1`、`/shrimply.project.v4.ProjectSignIn/*`、
`/shrimply.project.v4.ProjectService/*` を平文 HTTP/2 で転送してください。

## 共有プロジェクトとバージョン履歴

共同編集者はそれぞれ独立した再生ヘッドと選択範囲を保持します。重複しない編集は
最新のリビジョンに自動的にマージされます。アクティブな編集にはサーバー接続が
必要です。

- 単体の `.shrimp` ファイルと隣接する `.media` フォルダーをエクスポートするには、
  **名前を付けて保存** を使用します（両方を一緒に移動してください）。
- [Blender](../editor/integrations/blender.md) および
  [Manim](../editor/integrations/manim.md) のシーンは、共有プロジェクトに追加する
  前にメディアファイルへレンダリングしてください。
- **設定 → キャッシュ → クリア** は、サーバーストレージに影響を与えずに、
  ローカルにダウンロードされたメディアとピン留めされたリモート Ebi アセットを
  削除します。

### CLI でのバージョン履歴

Shrimply とプロジェクトサーバーは一緒にアップグレードしてください。CLI で
共有プロジェクトを指定するには `SERVER_URL#PROJECT_UUID` を使用します。

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

復元したリビジョンを新しいヘッドとして公開するには `--dry-run` を省略します
（その間に新しい編集が適用された場合、`--expected-head` により処理は中断されます）。

### プロジェクト埋め込みテキストファイル

プロジェクトでは、大文字と小文字を区別するパスにスクリプトやテキストデータを
埋め込むことができます。

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

埋め込み Ebi スクリプトはプロジェクトのファイルツリー内で相対インポートを解決し、
共有 Ebi スクリプトが取得するリモート HTTP アセットはすべての共同編集者のために
サーバー上にピン留めされます。

## ストレージ、設定、アップグレード

コンテナは `/data/projects.sqlite` と `/data/projects.sqlite.blobs/` を並べて
保存します。名前付きボリュームの代わりにホストのディレクトリをバインドマウント
する場合は、UID/GID `10001` から書き込み可能にして（例:
`sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`）`/data` にマウント
してください。両方のパスをまとめてバックアップまたは移動する前に、サーバーを
停止してください。

### 環境変数と CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS` のデフォルトは `0.0.0.0:27486`、Docker における
`DATABASE_PATH` のデフォルトは `/data/projects.sqlite` です（`--version` と
`--build-info` はバージョンメタデータを出力して終了します）。

| 変数 | 必須 | デフォルト | 説明 |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | はい | なし | サインイン用ユーザー名（空不可、`:` 不可）。 |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | はい | なし | サインイン用パスワード（空不可）。 |
| `SHRIMPLY_PROJECT_SERVER_NAME` | いいえ | ホスト名 | カタログおよび LAN 検出用の表示名（最大 80 文字）。 |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | いいえ | オン（非ループバック） | `0` を設定すると LAN DNS-SD（`_shrimply._tcp.local.`）を無効にします。 |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | いいえ | オフ | リモート再起動・アップグレード用の `packaging/project-server-maintenance.py` の Unix ソケットパス。 |
| `SHRIMPLY_BUILD_GIT_HASH` | いいえ | なし | リモートメンテナンスの検証に必要な 40 文字のコミット SHA。 |

### リモート再起動とアップグレード

Linux の Docker Compose ホスト上で、Compose と並べてメンテナンスマネージャーを
実行します。

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

コンテナ内に `./project-server-maintenance:/maintenance` をバインドマウントし
（ソケットファイル単体ではなくディレクトリをマウント）、
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` を設定
します。リバースプロキシを使用している場合は
`/shrimply.project.maintenance.v1.ProjectMaintenance/*` も転送してください。

| オプション | デフォルト | 説明 |
| --- | --- | --- |
| `--compose-file` | 必須 | `compose.yaml` へのパス。 |
| `--socket` | 必須 | Unix ソケットのホスト側パス。 |
| `--service` | `shrimply-project-server` | Compose サービス名。 |
| `--server-uid` | `10001` | ソケットへの接続を許可するホスト UID。 |
| `--pull` | オフ | アップグレード確認のため 5 分ごとにレジストリをポーリング（無効時は再起動のため 15 秒ごとにローカルイメージを確認）。 |
