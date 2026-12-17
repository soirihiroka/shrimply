# テキスト

`Text` は [Box レイアウト](../layout.md)に参加するスタイル付き複数行タイポグラフィを描画し、アニメーション付きの内容編集、フォント切り替え、および可視カーソルに対応します。

```ebi-demo-open
let sample = """
First   line.
Second line with several words.
AnExtraordinarilyLongWord
""".trim()

mut mode: "normal" | "pre-wrap" | "nowrap" | "pre-line" = "normal"
mut breaking: "normal" | "anywhere" = "normal"
mut panel_width = 300pt
let heading = <Text font_size={20pt} fill="blue2" position={[0pt,-90pt]}>{mode} · {breaking}</Text>
let panel = <Box width={panel_width} height={145pt} p-16 rounded-lg bg-card_bg_dark
    white_space={mode} overflow_wrap={breaking} overflow-x-hidden
    x_align={Align.Center} y_align={Align.Center}>
    <Text font_size={18pt} text={sample} />
</Box>
panel
heading

let resize = <Animation flow="sequence">
    {animate(panel_width, to=185pt, duration=1.4s, ease="smootherstep")}
    {animate(panel_width, to=300pt, duration=1.4s, ease="smootherstep")}
</Animation>

<Animation>
    {resize.repeat(3)}
    <Animation flow="sequence">
        {wait(800ms)}
        {animate(mode, to="pre-wrap", duration=0s)}
        {wait(1.6s)}
        {animate(breaking, to="anywhere", duration=0s)}
        {wait(1.2s)}
        {animate(mode, to="nowrap", duration=0s)}
        {wait(1.3s)}
        {animate(mode, to="pre-line", duration=0s)}
        {wait(1.5s)}
        {animate(mode, to="normal", duration=0s)}
        {animate(breaking, to="normal", duration=0s)}
    </Animation>
</Animation>
```


## 折り返しと空白文字

`Text` のデフォルトは `whitespace-normal` です（一方、[コード](../code.md)のデフォルトは `whitespace-pre` です）。`Text` に直接ユーティリティを適用するか、外側の `Box` から継承させるか、`white_space={mode}` をバインドして動的に切り替えます。

| ユーティリティ | 空白とタブ | 明示的な改行 | ボックス端での折り返し |
| --- | --- | --- | --- |
| `whitespace-normal` | 統合 | 統合 | あり |
| `whitespace-pre-wrap` | 保持 | 保持 | あり |
| `whitespace-pre-line` | 統合 | 保持 | あり |
| `whitespace-nowrap` | 統合 | 統合 | なし |
| `whitespace-pre` | 保持 | 保持 | なし |

固定幅を超える長いトークンを途中で折り返すには `wrap-anywhere` または `wrap-break-word`（`overflow_wrap`）を追加し、水平方向のはみ出しをクリップするには `overflow-x-hidden` を追加します。

## フォントとウェイト

- `Font(["Bricolage Grotesque", "sans-serif"])` は、インストール済みフォント、同梱フォント、リモートの Google Fonts、またはフォントファイルへの相対パスからなる優先順フォールバックリストを指定します。`Text` のデフォルトは `Font(["sans-serif"])`、[コード](../code.md)のデフォルトは `Font(["monospace"])` です。
- `font_size={24pt}`（または `text-sm`、`text-base`、`text-lg`、`text-xl`、`title`）および `font_weight={650}`（`1`〜`1000`、デフォルト `400`。バリアブルフォントでは中間のウェイトも滑らかに補間されます）を設定します。
- `fill="light1"`、`text-blue2`、または[線形グラデーション](../graphics.md#linear-gradients)を設定します。

## テキスト編集とカーソル

タイムライン上で `Text` 要素の文字列や `Font` を置き換えるには `.edit(...)` を使用し、1 始まりの `(row, column)` カーソルを 1 つ以上表示するには `TextCursor` 値を指定します。

```ebi-demo-open
let line = <Text font_size={28pt} font_weight={650} fill="light1"
    x_align={Align.Center} y_align={Align.Center}>Draft cut</Text>
line
wait(450ms)
line.edit("Draft timeline", animation="type", duration=650ms)
wait(450ms)
line.edit("Final timeline", animation="morph", duration=650ms)
wait(500ms)
```

```ebi-signature
text.edit(
    text?: String,
    font?: Font,
    animation: "morph" | "type" = "morph",
    duration: Duration = 0s,
    ease: Easing = "spring"
): Animation

TextCursor(
    row: Number,
    column: Number,
    shape: "bar" | "block" = "bar",
    color?: Color,
    width?: Length,
    radius?: Length
): TextCursor
```

- `"type"` は共通の接頭辞を保持し、最初の相違点までバックスペースで削除してから新しい文字を入力します。
- `"morph"` は残る文字を新しい位置へ移動させつつ、追加・削除された文字をフェード表示・フェードアウトします。
- `text` を省いて `line.edit(font=new_font)` を呼び出すと、その場でフォントだけを切り替えます（テキスト自体がシグナル駆動の場合は `font={sig_font}` をバインドします）。
- `Text` または[コード](../code.md)に `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]` を渡します（`"bar"` は挿入位置を示し、`"block"` は文字セル全体を覆います）。
