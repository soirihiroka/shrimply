# 仕組み

`shrimply-project-server` は、共有 Shrimply プロジェクト、リビジョン履歴、コンテンツアドレス指定メディア、およびライブキャプチャセッションを HTTP/2 上の gRPC（プロトコル 6、デフォルトポート `27486`）でホストします。

- **`GET /v1`** は、サインイン前の互換性チェック用にプロトコルバージョン、ビルドバージョン、Git リビジョン、およびサーバー名を返します。
- **LAN 検出**は、`SHRIMPLY_PROJECT_SERVER_DISCOVERY=0` が設定されていない限り、非ループバックアドレス上で DNS-SD により `_shrimply._tcp.local.` をアドバタイズします。
- **ストレージ**は、メタデータ、リビジョン、および埋め込みテキストファイルを 1 つの SQLite データベースに保持し、重複排除されたバイナリメディアを `<database>.blobs/<sha256>` に保存します（再開可能なチャンクアップロード、バイト範囲読み取り、共有波形ピークに対応）。**キャッシュをクリア**を実行すると、ローカルにダウンロードされたメディアと Ebi アセットが削除されます。

## 共有プロジェクト

プロジェクトの作成時に**保存場所**で[プロジェクトサーバー](install.md)を選択するか、ランチャーから既存の共有プロジェクトを開きます。共同編集者はそれぞれ独立した再生ヘッドと選択範囲を保持します。重複しない編集は最新のリビジョンにマージされますが、アクティブな編集にはサーバー接続が必要です。

**名前を付けて保存**を使用すると、ローカルの `.shrimp` ファイルと隣接する `.media` フォルダを書き出せます（両方を一緒に移動してください）。Blender や Manim のソースは、共有プロジェクトへ読み込む前にメディアへレンダリングしてください。また、サーバーは接続されたホスト間で共有ライブキャプチャストリームやリモート録画をオンデマンドで中継します。

## バージョン履歴

公開された編集ごとにリビジョンが作成されます。Shrimply とプロジェクトサーバーは一緒にアップグレードしてください。CLI で共有プロジェクトを指定するには `SERVER_URL#PROJECT_UUID` を使用します。

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

復元したリビジョンを新しいヘッドとして公開するには、`--dry-run` を外して実行します（新しい編集が先に到着していた場合、`--expected-head` により復元は拒否されます）。

## プロジェクトのテキストファイル

プロジェクトには、大文字と小文字を区別するパス配下にスクリプトやテキストデータを埋め込むことができます（最大 512 ファイル、各 256 KiB、合計 2 MiB まで）。ダイジェストチェックにより、古い書き込みが同時編集を上書きするのを防ぎます。

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

埋め込まれた Ebi スクリプトはプロジェクトのファイルツリー内で相対インポートを解決します。共有 Ebi スクリプトによって取得されたリモート HTTP アセットは、すべての共同編集者向けにサーバー上で固定（ピン留め）されます。
