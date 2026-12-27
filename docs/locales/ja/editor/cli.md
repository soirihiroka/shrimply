# CLI

デスクトップでは、**設定 → 連携 → コマンドライン** の下にある **インストール** を選択して、`shrimply` と `ebi` を `PATH` に追加します（その後、ターミナルを開き直してください）。`ebi` リンクは、同じ実行ファイルを通じて [Ebi CLI](../ebi/cli.md) を実行します。

## コマンドを探す

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

プロジェクトを選択するには `--project PATH` を、対応している編集をプレビューするには `--dry-run` を使用します。

## プロジェクトとアクティブなセッション

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

どちらのコマンドも `target` を返し、それを `--project` に渡すか、`SHRIMPLY_PROJECT`（ローカルの `.shrimp` パスまたは `SERVER_URL#PROJECT_UUID`）で設定できます。クリップのターゲットを毎回繰り返さずに済ませるには、`clips list` で取得したクリップ UUID を `SHRIMPLY_CLIP` に設定してください。明示的なフラグは環境変数のデフォルト値を上書きします。

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## プロジェクトをレンダリングする

エディターを開かずに `.shrimp` プロジェクトをレンダリングします（アクティブなセッションが存在する場合、レンダリングはその現在のスナップショットを使用します）。

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

[外部タイムライン](interchange.md)を読み込んだ場合は、最初にエディター内で `.shrimp` として保存してください。Blender および Manim のソースは、あらかじめ **設定 → 信頼済みソース** で承認されている必要があります。

## 再生のベンチマーク

- `shrimply player performance --project project.shrimp` は、開いているエディターセッションからローリング平均 / P95 / P99 のタイミング（ナノ秒単位）を読み取ります。
- `shrimply player benchmark --project project.shrimp --frames 120` は、ネイティブのプレビューワーカー上でヘッドレスのコールドパスとウォームパスを実行し、スループット、レイテンシ、ステージごとのプロファイリング結果を報告します。
