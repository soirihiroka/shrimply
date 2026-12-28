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
2. 新しいプロジェクトを作成するときに **場所** でサーバーを選択するか、
   ランチャーから既存の共有プロジェクトを開きます。

リバースプロキシの背後で運用する場合は HTTPS を終端し、URL パスプレフィックスを
取り除いたうえで `GET /v1`、`/shrimply.project.v4.ProjectSignIn/*`、
`/shrimply.project.v4.ProjectService/*` を平文 HTTP/2 で転送してください。

## 共有プロジェクトとバージョン履歴

デスクトップデータベースと共有プロジェクトでは同じ履歴グラフを使用します。エディターで **プロジェクト設定 → 履歴** を開くか、ランチャーで **プロパティ → 履歴** を開いてください。グラフにはすべてのブランチが最新のリビジョンを上にして表示されます。各点がリビジョンを表し、色付きの線を下へたどるとブランチの分岐元がわかります。**HEAD** は現在開いているブランチを示し、星印はデフォルトブランチを示します。

リビジョンを選択すると、グラフの下部にその説明と親リビジョンからの変更点が表示されます。編集された各プロパティは変更前と変更後の値が並べて表示されます（例: **キャンバスの幅** 1920 → 1080）。サイドバーでブランチやチェックポイントを選択すると、その位置へジャンプできます。行を右クリックするか **⋮** メニューを開くと、そのリビジョンに対する操作を行えます。**ここから比較** を選ぶと、比較を終了するまで選択したリビジョンが比較の起点になります。

矢印をクリックして編集グループを展開または折りたたみます。分岐点はグループを折りたたんでいても表示されたままになります。継承された編集は、実際に変更が行われたブランチ上に 1 度だけ表示されます。

- **プレビュー** は読み取り専用のコピーを別のデスクトップウィンドウで開きます。
- **このバージョンに切り替え** は任意のリビジョンの編集可能なコピーを開きます。最初に変更を保存した時点でそのリビジョンから新しいブランチが作成されます。編集せずに閉じれば新しいブランチは作成されません。
- リビジョンを選択してそのブランチを開く、名前を変更する、または **デフォルトに設定** を実行できます。デフォルトの変更は次回以降のオープンに適用され、すでに別のブランチで作業中のエディターには影響しません。
- **チェックポイントを作成…** では、リビジョンにタイトルと任意の説明を付けられます。チェックポイントは、共同編集者の作業を含め、前のチェックポイント以降のすべての編集をグループ化します。それ以降の編集はブランチの先端にグループ化されます。任意のグループを展開すると、個別の編集に対して比較、チェックアウト、チェックポイントの作成を行えます。展開状態は自分の表示にのみ適用されます。
- チェックポイントは、そのリビジョンを含むすべてのブランチに表示されます。たとえば、線形履歴上でリビジョン 10 と 30 にチェックポイントがある状態でリビジョン 20 にチェックポイントを追加すると、グループは 11–20 と 21–30 に分割されます。これを削除するとグループは再び統合されます。すべてのリビジョンは引き続き利用可能です。

同じブランチ上の共同編集者は、それぞれ独立した再生ヘッドと選択状態を保持します。Shrimply は競合しない編集を最新のリビジョンへ自動的に適用します。同時編集で競合が発生した場合、**新規ブランチとして保存** を選ぶと自分の下書きを別ブランチに保存して開けます。**ブランチを再読み込み** は、確認のうえで自分の下書きを共有バージョンに置き換えます。アクティブな編集にはサーバー接続が必要です。各リビジョンの親は最大 1 つで、ブランチ間のマージはありません。

- **名前を付けて保存…** は、現在の共有リビジョンを新しいローカルの `.shrimplydb` プロジェクトまたは `.shrimp` スナップショットとして保存します。サーバー上の履歴はサーバーに残ります。保存したファイルと一緒に隣接する `.media` フォルダも保持してください。
- [Blender](../editor/integrations/blender.md) および [Manim](../editor/integrations/manim.md) シーンはローカルのデスクトッププロジェクトでのみサポートされています。これらは外部のローカルツールを実行し、サーバーにバンドルされていないローカルのインポートや外部アセットに依存するためです。共有プロジェクトに追加する前に、メディアファイルへレンダリングしてください。
- **設定 → キャッシュ → クリア** は、サーバーストレージに影響を与えずに、ローカルにダウンロードされたメディアやピン留めされたリモート Ebi アセットを削除します。

### CLI でのバージョン履歴

Shrimply と Project Server は一緒にアップグレードしてください。CLI で共有プロジェクトを指定して現在のデフォルトブランチを追従するには、`SERVER_URL#PROJECT_UUID` を使用します。

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history branches
shrimply --project "$shared_project" project history list --grouped
shrimply --project "$shared_project" project history checkout --revision 8
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history checkpoint --revision 12 --name 'Review cut' --description 'Trimmed the opening scene'
shrimply --project "$shared_project" --dry-run project history remove-checkpoint --revision 12
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

`checkout` または `branches` から返された `target` を次の `--project` 引数として渡すと、そのブランチにとどまれます。チェックアウトを実行するたびに新しいターゲットが作成されるため、編集を続けるには同じターゲットを再利用してください。`branches` で取得したブランチ ID を使い、`project history rename-branch --branch UUID --name NAME` や `project history make-default --branch UUID` を実行できます。すべての編集を一覧表示するには `--grouped` を省略してください。

`restore` で `--dry-run` を省略すると、復元したリビジョンが新しい HEAD として公開されます（`--expected-head` を指定すると、その間に新しい編集が追加されていた場合に中止されます）。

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

コンテナは `/data/projects.sqlite` と `/data/projects.sqlite.blobs/` を並べて保存します。名前付きボリュームの代わりにホストディレクトリをバインドマウントする場合は、UID/GID `10001` から書き込み可能にし（例: `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`）、`/data` にマウントしてください。両方のパスをまとめてバックアップまたは移動する前に、サーバーを停止してください。

プロジェクトプロトコル 7 に対応するため、エディターとサーバーを一緒にアップグレードしてください。初回起動前に両方のパスをバックアップしてください。アップグレードにより、既存のリビジョンは **Main** に配置され、ID は保持されたまま、既存のバージョン名はチェックポイントに変換されます。ロールバックするには、アップグレード前のデータベースと blobs を一緒に復元してください。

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
