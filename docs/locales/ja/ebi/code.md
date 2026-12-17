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


インラインコードはリテラル XML ボディまたは `lang="..."` を添えた `code={source}` として渡すか、`src="file.py"` でシーンからの相対ファイルを読み込みます。固定サイズを設定すると[スクロール](layout.md#overflow-and-scrolling)や[長い行の折り返し](layout/text.md#wrapping-and-whitespace)が行えます。`TextCursor` のオプションについては[テキストとフォント](layout/text.md#text-editing-and-cursors)を参照してください。

同梱言語：Ebi、Python、Rust、JavaScript、TypeScript、TSX、C/C++、JSON、Bash、TOML、YAML、SQL、およびプレーンテキスト。

## パッチと編集

```ebi-signature
code.edit(text?: String, font?: Font, animation: "morph" | "type" = "morph"): Animation
code.patch(patch?: String, src?: String, animation: "morph" | "type" = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: "morph" | "type" = "morph",
               file?: String): Animation
```

- ブロック全体（`code.edit`）または選択範囲（`selection.edit`）を置換するか、ユニファイド diff を適用します（`code.patch`。ディスクから読み込む場合は `src="..."`、複数ファイル diff の場合は `file="..."` を指定）。
- `"type"` は最初の相違点までバックスペースで消去してから置換文字列を入力し、`"morph"` は残るトークンを移動させて追加・削除されたテキストをクロスフェードします。
- `edit` のデフォルト所要時間は `0s`、`patch` のデフォルトは `ease="spring"` 付きで `300ms` です。

## 範囲の選択

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` は一意の一致を必要とし（`occurrence` で曖昧さを解消）、`ranges` はすべての一致を返します。行・列・文字位置・出現回数は 1 始まりです（`end_line` は両端を含む）。`patch` 適用後は範囲を再クエリしてください。

| セレクタ | 一致対象 |
| --- | --- |
| `name="WorkQueue.push"` | 修飾名または一意の単純名による宣言。 |
| `level=2` | 構文木の深さ。 |
| `line=24, end_line=28` | 両端を含む行範囲。 |
| `line=24, column=8, length=5` | 行内の区間。 |
| `character=120, length=8` | 全体の文字オフセットと長さ。 |
| `regex=r"return [0-9]+", occurrence=2` | 正規表現の一致箇所。 |
| `within=code.range(name="WorkQueue")` | 別のセレクタを外側の範囲内に制限。 |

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

- `fold` と `unfold` のデフォルト所要時間は `100ms` です（`selection` を含む最も内側のスコープを対象とします）。
- `CodeStyle` は `fill`、`background`、`opacity`、`bold`、`italic`、`underline`、`strike` を設定します。`CodeTheme` はキャプチャルール、`selection` 色、`selection_radius`、`inactive_opacity` を設定します。`CodeSpan` は明示的な範囲を上書きします。
- `code.select()` はハイライトを解除し、`code.style(spans=[])` はスパンの上書きをクリアします。
