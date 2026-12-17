# 程式碼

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


以字面 XML 內容或搭配 `lang="..."` 的 `code={source}` 傳入行內程式碼，或透過 `src="file.py"` 載入相對於場景的檔案。固定尺寸可讓您[捲動](layout.md#overflow-and-scrolling)或[將長行換行](layout/text.md#wrapping-and-whitespace)；關於 `TextCursor` 選項，請參閱[文字與字型](layout/text.md#text-editing-and-cursors)。

內建語言：Ebi、Python、Rust、JavaScript、TypeScript、TSX、C/C++、JSON、Bash、TOML、YAML、SQL 與純文字。

## 修補與編輯

```ebi-signature
code.edit(text?: String, font?: Font, animation: "morph" | "type" = "morph"): Animation
code.patch(patch?: String, src?: String, animation: "morph" | "type" = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: "morph" | "type" = "morph",
               file?: String): Animation
```

- 取代整個區塊（`code.edit`）、選取範圍（`selection.edit`），或套用統一格式 diff（`code.patch`，傳入 `src="..."` 以從磁碟讀取，傳入 `file="..."` 以處理多檔案 diff）。
- `"type"` 會退格至第一處差異再鍵入取代內容；`"morph"` 會移動保留的語彙單元並對新增或移除的文字執行交叉淡入淡出。
- `edit` 預設為 `0s`；`patch` 預設為 `300ms` 並搭配 `ease="spring"`。

## 選取範圍

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` 需要唯一相符項目（可使用 `occurrence` 消除歧義）；`ranges` 會回傳所有相符項目。行、欄、字元與出現次數皆從 1 開始（`end_line` 為包含端點）。套用 `patch` 後請重新查詢範圍。

| 選取器 | 比對對象 |
| --- | --- |
| `name="WorkQueue.push"` | 依完整限定名稱或唯一簡稱比對宣告。 |
| `level=2` | 語法樹深度。 |
| `line=24, end_line=28` | 包含起訖行的行區間。 |
| `line=24, column=8, length=5` | 單行內的片段。 |
| `character=120, length=8` | 全域字元偏移與長度。 |
| `regex=r"return [0-9]+", occurrence=2` | 正規表示式比對。 |
| `within=code.range(name="WorkQueue")` | 將另一個選取器限制在外層範圍內。 |

## 摺疊與樣式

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

- `fold` 與 `unfold` 預設為 `100ms`（作用於包含 `selection` 的最內層作用域）。
- `CodeStyle` 設定 `fill`、`background`、`opacity`、`bold`、`italic`、`underline` 與 `strike`；`CodeTheme` 設定擷取規則、`selection` 色彩、`selection_radius` 與 `inactive_opacity`；`CodeSpan` 會覆寫明確範圍。
- `code.select()` 會清除醒目提示；`code.style(spans=[])` 會清除片段覆寫。
