# コード

```ebi-demo-open
type PreviewEdit = "type" | "morph"
let effect: PreviewEdit = "type"
let pattern = r"0[0-9]"
let replacement = "04"
mut row = 1
mut column = 1
mut cursor_shape: "block" | "bar" = "block"
sig cursors: List<TextCursor> = [TextCursor(row, column, shape=cursor_shape)]
fn highlight(radius: Length): CodeTheme {
    return CodeTheme(selection=Color("#3584e470"), inactive_opacity=0.65, selection_radius=radius)
}

let view = <Code lang="python" width={84%} h-134 font_size={13pt} line_height={18pt}
    theme={highlight(0pt)} cursors={cursors} line_numbers={true} scope_indicators={true}
    position={[0pt, -14pt]} x_align={Align.Center} y_align={Align.Center}>
    def summarize(items):
        total = sum(items)
        return f"{total:02}"

    def report(items):
        label = summarize(items)
        return f"Total: {label}"
</Code>
let command_hint = <Text font={Font(["monospace"])} font_size={14pt} fill="blue2"
    position={[0pt, 81pt]} x_align={Align.Center} y_align={Align.Center}>NORMAL</Text>
view
command_hint
wait(450ms)
command_hint.edit("3Gf0v")
row = 3
column = 21
view.range(regex="0", within=view.range(name="summarize")).select(duration=250ms, ease="smooth")
wait(350ms)
command_hint.edit("l")
column = 22
view.range(regex=pattern).select(duration=250ms, ease="smooth")
view.style(theme=highlight(2pt), duration=500ms, ease="smooth")
wait(400ms)
command_hint.edit("<Esc>")
view.select(duration=200ms)
command_hint.edit(":%s/" + pattern + "/" + replacement + "/")
view.range(regex=pattern).select(duration=250ms, ease="smooth")
wait(650ms)
cursor_shape = "bar"
view.range(regex=pattern).edit(code=replacement, duration=750ms, animation=effect)
wait(400ms)
cursor_shape = "block"
command_hint.edit("ggzc")
row = 1
column = 1
view.range(name="summarize").fold(duration=150ms, ease="smooth")
wait(650ms)
command_hint.edit("zo")
view.range(name="summarize").unfold(duration=150ms, ease="smooth")
wait(900ms)
```

プレビューでは Vim の編集操作シーケンスが再現されます。`v` で文字単位の選択を開始し、
`l` で選択範囲を拡張し、`:%s` で正規表現の一致箇所を置換し、`zc` と `zo` で
`summarize` の折りたたみを閉じたり開いたりします。ソース内の `replacement` を変更したり、`effect = "morph"` を試したりしてみてください。

インラインソースには `lang` を指定し、`code={source}` またはリテラル XML ボディとして
渡します。シーンソースからの相対パスでファイルを読み込むには `src="file.py"` を使用します。
固定サイズを指定すると、[スクロール](elements/box.md#scrolling)や[長い行の折り返し](elements/text.md)ができます。

`Code` のデフォルトは等幅フォント（monospace）、`Text` のデフォルトはサンセリフ（sans-serif）です。

どちらもカーソルのリストを受け取ります。行番号と列番号は 1 から始まります。`"bar"` カーソルは
挿入位置を示します。`"block"` カーソルはデフォルトで次の文字を覆います。
どちらの形状も `color`、`width`、または `radius` を設定してカスタマイズできます。

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## パッチと編集

`CodeStyle`、`CodeTheme`、`CodeSpan` は、同名のコンストラクタが返すレコード型です。
`Text.edit` と `Code.edit` のデフォルトの所要時間は `0s` です。
折りたたみと展開のデフォルトは `100ms`、その他の時間付きメソッドのデフォルトは `300ms` です。
時間付き編集の緩急を変更するには `ease` を設定します。
デフォルトは `"spring"` です。

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

`Text` または `Code` に対して `edit(text, font=...)` を使用すると、
タイムライン上で内容を置換できます。現在のテキストを保持したままフォントだけを変更するには `edit(font=...)` を
使用します。シグナルで駆動されるテキストを時間経過で変化させるには、フォントをシグナルに
バインドします。`Code` は置換後のコードを現在の言語で構文ハイライトします。
ソース範囲を置換するには `selection.edit(code=...)` を使用し、unified diff 文字列を適用するには
`code.patch(patch=...)` に渡します。どちらのメソッドも、インラインの文字列の代わりに
`src=...` で置換用ファイルやパッチファイルを指定できます。
diff に複数ファイルの変更が含まれる場合は `file` を指定してください。

* `type` は変更区間の共通接頭辞を保持し、最初の相違箇所までバックスペースで削除してから置換後のテキストを入力します。
* `morph` は残るテキストを移動させ、追加または削除される文字をフェードさせます。

`EditAnimation` は `"type" | "morph"` です。時間付きメソッドは `"linear"` や `"smooth"` などの `Easing` を受け取ります。

## 範囲の選択

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` にはセレクタと一意な一致が必要です。`ranges` はすべての一致を返します
（空の場合もあります）。`occurrence` は `range` でのみ使用できます。

| セレクタ | 意味 |
| --- | --- |
| `name="WorkQueue.push"` | 修飾された宣言名。一意な単純名も指定できます。 |
| `level=2` | 構文の深さ。 |
| `line=24, end_line=28` | ソース行の範囲。 |
| `line=24, column=8, length=5` | ソース行内のテキスト。 |
| `character=120, length=8` | ファイル先頭からの文字オフセット位置のテキスト。 |
| `regex="return [0-9]+", occurrence=2` | 正規表現による一致。正規表現の中括弧には raw 文字列を使用します。 |
| `within=code.range(name="WorkQueue")` | 別のセレクタの検索対象をこの範囲内に制限します。 |

行番号、列番号、文字位置、出現回数（`occurrence`）はいずれも 1 から始まります。`end_line` セレクタは
その行を含みますが、返される `CodeRange` の終端は排他的（exclusive）です。
バインドされた範囲は特定のビュー／リビジョンに紐づきます。パッチ適用後は再度クエリしてください。インラインチェーンは
アニメーション配置時に解決されます。

## 折りたたみとスタイル

```ebi-demo-open
let alternate: "fade" | "morph" = "fade"
let view = <Code lang="python" width={86%} h-114 font_size={12pt}
    line_numbers={true} scope_indicators={true}
    x_align={Align.Center} y_align={Align.Center}>
    def total(x, y):
        result = x + y
        return result

    print(total(2, 3))
</Code>
let scope = view.range(name="total")
view
wait(500ms)
scope.fold(duration=300ms, ease="linear")
wait(400ms)
scope.unfold(duration=300ms, ease="linear")
wait(500ms)
scope.fold(animation=alternate, duration=300ms, ease="linear")
wait(400ms)
scope.unfold(animation=alternate, duration=300ms, ease="linear")
wait(500ms)
```

最初の折りたたみと展開では、デフォルトで `"collapse"` と `"expand"` が使用されます。下の行が
移動するのに合わせて本体の表示高さが変化します。2 つ目のペアでは `"fade"` を使用して
レイアウトをクロスフェードします。`alternate = "morph"` に変更して、残るテキストを移動させつつ
変化する部分だけをフェードさせる動作も試してみてください。

```ebi-signature
selection.fold(animation: "collapse" | "morph" | "fade" = "collapse"): Animation
selection.unfold(animation: "expand" | "morph" | "fade" = "expand"): Animation
selection.select(): Animation
selection.scroll_to(align: "nearest" | "start" | "center" | "end" = "nearest"): Animation
selection.style(style: CodeStyle): Animation
code.select(ranges?: List<CodeRange>): Animation
code.style(spans?: List<CodeSpan>, theme?: CodeTheme,
           line_numbers?: Bool, scope_indicators?: Bool): Animation
```

折りたたみは 1 つのスコープに対して独立して作用します。行指定または正規表現による選択では、
それを含む最も内側のスコープが対象になります。`code.fold(range=selection)` および
`code.unfold(range=selection)` でも同じアニメーションオプションを使用できます。

`CodeStyle` には塗りつぶし（fill）、背景、不透明度、太字、斜体、下線、取り消し線を
指定できます。`CodeTheme` は名前付きキャプチャルールを適用し、`CodeSpan` は明示的な
ソース範囲を上書きします。後から指定したスパンが優先されます。`code.select()` で選択を解除し、
`code.style(spans=[])` でスパンの上書きを解除します。

`CodeTheme` の `selection` を設定すると選択ハイライトの色と不透明度を制御でき、
`selection_radius` を設定すると角丸の半径を制御できます。範囲選択中に
`code.style(theme=..., duration=...)` を使用すると、これらの変更をアニメーション化できます。
周囲のコードを完全な不透明のまま保つには `inactive_opacity=1` を設定します。

行番号とスコープインジケーターはデフォルトで非表示です。`code.style(line_numbers=true, scope_indicators=true)` で
これらをアニメーション表示できます。スコープのシェブロン（矢印）は折りたたみに合わせて回転します。
シグナルが所有するプロパティは、別のスタイル変更やパッチ適用ではなく、
そのシグナルの入力を通じて変更する必要があります。

同梱されている言語は、Ebi、Python、Rust、JavaScript、TypeScript、TSX、C/C++、JSON、
Bash、TOML、YAML、SQL、およびプレーンテキストです。構文エラーのあるコードも、
構文診断付きでそのまま表示されます。
