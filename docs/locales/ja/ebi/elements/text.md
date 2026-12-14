# テキスト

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

折り返しルールの変更に合わせてパネルの幅が狭くなったり広くなったりします。*First* の後の空白、*Second* の前の改行、および長い単語がどこで折り返されるかに注目してください。

三重引用符は改行と空白をそのまま保持します。文字列の両端の空白文字を削除するには `.trim()` を呼び出します。波括弧をリテラルテキストとして扱いたい場合は `r"""` を使用します。

## 折り返しルールの選択

`Text` の初期設定は `whitespace-normal` です。テキスト自体または親の `Box` にユーティリティを適用するか、アニメーション中にルールを変更するには `white_space={mode}` をバインドします。

| ユーティリティ | 空白とタブ | 明示的な改行 | ボックス端での折り返し |
| --- | --- | --- | --- |
| `whitespace-normal` | 統合 | 統合 | あり |
| `whitespace-pre-wrap` | 保持 | 保持 | あり |
| `whitespace-pre-line` | 統合 | 保持 | あり |
| `whitespace-nowrap` | 統合 | 統合 | なし |
| `whitespace-pre` | 保持 | 保持 | なし |

固定幅からはみ出す長い単語を途中で折り返すには、`wrap-anywhere` または `wrap-break-word` を使用します。はみ出した部分をクリップするには `overflow-x-hidden` を使用します。[Code](../code.md) はデフォルトで `whitespace-pre` になっており、行が折り返されてもソース行番号を維持します。

## フォントの選択

フォントファミリーとサイズを選択するには、`font_size={24pt}` と `font={Font(["sans-serif"])}` を設定します。

テキストを太くするには `font_weight={650}` を設定します。ウェイトの範囲は 1 から 1000 で、デフォルトは 400 です。バリアブルフォントでは、名前付きスタイルの中間のウェイトも使用できます。
