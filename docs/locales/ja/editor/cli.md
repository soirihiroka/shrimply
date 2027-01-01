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

どちらのコマンドも `--project` に渡せる、または `SHRIMPLY_PROJECT` に設定できる `target`（ローカルの `.shrimplydb` パスまたは `SERVER_URL#PROJECT_UUID`）を返します。`clips list` で取得したクリップ UUID を `SHRIMPLY_CLIP` に設定すると、クリップターゲットの指定を省略できます。明示的なフラグは環境変数のデフォルト値を上書きします。

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

新しいデスクトッププロジェクトを作成する場合は、未使用のデータベースパスを指定してください。既存の `.shrimp` スナップショットを開くと、新しいコピーとして読み込まれます。`--destination` を省略すると、スナップショットと同じ場所に未使用のファイル名が割り当てられます。

```console
$ shrimply --project demo.shrimplydb project create --name Demo
$ shrimply --project demo.shrimplydb project export --destination demo.shrimp
$ shrimply --project demo.shrimp project open --destination review.shrimplydb
$ shrimply --project review.shrimplydb project history list --grouped
$ shrimply --project review.shrimplydb project history checkout --revision 0
```

返された `target` を次の `--project` 引数として渡すと、そのチェックアウトを編集できます。データベースのパスのみを指定した場合はデフォルトブランチを追従します。ローカルプロジェクトと共有プロジェクトでは同じ [履歴コマンド](../servers/project-server.md#cli-version-history) を使用できます。

## プロジェクトをレンダリングする

エディターを開かずに `.shrimplydb` プロジェクトをレンダリングします（アクティブなセッションがある場合は、その現在のスナップショットを使用してレンダリングされます）:

```console
$ shrimply render --project project.shrimplydb -o video.mp4
$ shrimply render --help
```

先にエディターで [外部タイムライン](interchange.md) を読み込み、`.shrimplydb` として保存してください。Blender および Manim のソースは、あらかじめ **設定 → 信頼済みソース** で承認しておく必要があります。

## 再生のベンチマーク

- `shrimply player performance --project project.shrimplydb` は、開いているエディターセッションからローリング平均 / P95 / P99 のタイミング（ナノ秒単位）を読み取ります。
- `shrimply player benchmark --project project.shrimplydb --frames 120` はプレビューワーカー単体を計測し、スループット、レイテンシ、ステージごとのプロファイリング結果を報告します。`--replays 1` を追加すると、スループット計測パスの前にプロジェクトのフレームレートで初回再生と 1 回のリピート再生を実行します。ワーカーのプレビューサイズを指定するには `--preview-extent '[1280,720]'` を使用してください。
- `shrimply player benchmark --project project.shrimplydb --editor --frames 120 --replays 1` は別ウィンドウでエディターを開き、最初の 120 フレームを 2 回再生した後、ウィンドウを閉じて結果を報告します。エディターは実際のプレビューサイズを使用します。

どちらのベンチマークモードも保存済みのプロジェクトを読み込みます。再生を開始せずにリクエストを検証するには `--dry-run` を、特定のコンテンツリビジョンを要求するには `--if-revision REVISION` を使用してください。

ベンチマーク実行中はウィンドウを表示したままにし、トランスポートやウィンドウサイズを変更しないでください。エディターモードにはローカルデータベースまたは共有プロジェクトが必要です。エディターは通常のオーディオ、タイムライン、プレビュー設定で再生されます。実行結果には、リクエストされたプレビュー範囲（ピクセル単位）と表示された各ピクチャのテクスチャ解像度が報告されます。範囲指定のないプレビューレンダリングでは extent が null になります。

`presentations` の各エントリは、スケジュールされた 1 つのプロジェクトフレームに対応します。再生開始からの相対時間として、リクエスト、ワーカー完了、ウィンドウ表示の各時刻を記録します。ここでの表示（presentation）とはエディターがウィンドウバッファをコンポジターへ提出したことを意味し、物理ディスプレイのスキャンアウトは計測しません。

- `latency_ns` は再生クロック上のスケジュールされたフレーム境界から表示までの時間を計測し、実際のリクエスト所要時間を下限とします。
- `missed_frames` には遅延、スキップ、未表示のフレームが含まれます。`max_consecutive_misses` は最長の連続ミス数を示します。
- `p95_ns` はパス全体を対象に順位付けします。未表示のフレームは計測済みのすべてのレイテンシより後に順位付けされます。その結果 95 パーセンタイルが未表示フレームに該当する場合、結果は null になります。
- `p95_delivery_interval_ns` は連続して表示されたピクチャ間の間隔を計測します。`profile` 内のタイミング行は直近のサンプルのみを対象としています。
