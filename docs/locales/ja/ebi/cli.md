# CLI

[デスクトップCLIインストーラー](../editor/cli.md)は、`ebi` と `shrimply` の両方を追加します。Ebiツールは `ebi` で直接実行するか、`shrimply ebi` を通じて実行します。スタンドアロンの `ebi` バイナリもこれらのツールに対応しています。

```console
$ shrimply ebi check scene.ebi
$ shrimply ebi watch scene.ebi --output preview.png
$ shrimply ebi render scene.ebi --time 500ms --output frame.png
$ shrimply ebi render deck.ebi --page 2 --output slide-02.png
$ shrimply ebi pages deck.ebi --output slides/
$ shrimply ebi video scene.ebi --output animation.mp4
```

## スクリプトと対話セッション

`ebi run FILE` は、最後の式または明示的な `return` の値を出力します。結果がないエントリは `()` を出力します。標準入力を使用する場合は `ebi run -` を、構造化された結果を出力する場合は `--json` を使用してください。

```console
$ printf 'let price = 12\nprice * 3\n' | ebi run -
36
$ ebi repl
```

Ebiプロンプトで、式を入力したり関数を定義したりします。

```ebi-repl
> let price = 12
> fn triple(value: Number): Number {
...     return value * 3
... }
> triple(price)
36
```

REPLでは、Tabキーを押すとEbiの名前、メンバー、名前付き引数を補完できます。矢印キーで行を編集したりセッション履歴を呼び出したりできます。閉じられていないブロックや呼び出しは `...` プロンプトで継続します。Ctrl-Cは現在の入力を消去し、`.reset` はセッションの定義を消去し、Ctrl-Dまたは `.exit` はセッションを終了します。インポートとアセットは、標準入力およびREPLの場合はカレントディレクトリから、`ebi run FILE` の場合はスクリプトのディレクトリから解決されます。どちらのサブコマンドも `shrimply ebi` の下で動作します。

## サブコマンド

* `lint`: データアセットを読み込んだりフレームを構築したりすることなく、エントリファイルとそのインポートを解析・型チェックし、静的なパフォーマンス警告を報告します。
* `check`: 値を完全に評価し、ビジュアルコントラクトを検証し、ネイティブのジオメトリチェックを強制的に実行します。
* `fmt FILE`: ソースを評価せずに正規フォーマットされたソースを出力します。変更が必要な場合に終了コード1で終了するには `--check`、その場でアトミックに更新するには `--write`、標準入力を使用するには `-` を指定します。レイアウトフラグには `--indent-width 2`、`--line-width 80`、`--tabs` があります。フォーマットを強制するには、`lint`/`check --check-format` を `--deny-warnings` と組み合わせて使用します（コード `F101`）。
* `duration`: レンダリングを行わずに正確なタイムラインのデュレーションを計算します。明示的な無期限アニメーションに対しては（有限プレフィックスとともに）`forever` を報告します。
* `inspect`: ソースの依存関係、リフレクトされた入力、解決された型とシンボル、時間的レイアウト、検証エビデンス、および診断情報をJSONとして書き出します。
* `render` / `pages` / `video` / `watch`: 単一フレームのレンダリング（`--time`、`--frame`、または 1 始まりの `--page`）、すべてのプレゼンテーションページの出力ディレクトリへのレンダリング（`pages --output DIR`）、H.264 MP4 動画の書き出し、またはファイルシステムの変更を監視して自動再レンダリングを行います。終了しないシーンの動画を書き出すには、有限の `--duration` が必要です。
* `profile`: PNGのラスタライズやエンコードを行わずに、準備フェーズとコールド/ウォームフレームパスを計測します。

デスクトップ版をインストールしている場合、`ebi video` または `shrimply ebi video` のいずれを使用してもGPUフレームがプラットフォームのH.264エンコーダーに送信されます。別途ビルドされたスタンドアロン実行ファイルは `--ffmpeg PATH` を受け付け、選択されたFFmpeg実行ファイルへRGBAをストリーミングします。

## リフレクト入力の上書き

`--set` を使用して、`reflect(...)` 入力に型付きJSON値を渡します。この例を `scene.ebi` として保存してください。

```ebi
let seconds = reflect(2)
wait(seconds * 1s)
```

```console
$ shrimply ebi check scene.ebi --set scene.ebi::seconds=4
```

## デフォルト値、フラグ、および終了コード

* デフォルト値: `1920×1080`、`30` FPS、`96` DPI（`--width`、`--height`、`--fps`、`--dpi` で上書き可能）。
* `--progress` は、標準出力を変更せずに、フェーズごとのJSON進捗情報を標準エラー出力に出力します。
* `--warn-operations N` および `--warn-prepare-ms N` は警告のしきい値を調整します（実行上限ではありません）。
* 終了ステータス: 成功時は `0`、検証/評価エラーまたは `--deny-warnings` によって拒否された警告がある場合は `1`、無効な引数の場合は `2`。
