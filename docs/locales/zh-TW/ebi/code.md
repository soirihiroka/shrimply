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

預覽會依循 Vim 編輯序列進行。`v` 開始字元選取，`l` 延伸選取範圍，`%s`（即 `:%s`）取代正規表示式比對結果，而 `zc` 與 `zo` 則分別收合與展開 `summarize` 摺疊區段。請試著在原始碼中修改 `replacement`，或嘗試設定 `effect = "morph"`。

為行內原始碼指定 `lang`，並以 `code={source}` 或字面 XML 內容傳入。使用 `src="file.py"` 可載入相對於場景原始碼的檔案。固定尺寸可讓您[捲動](elements/box.md#scrolling)或[將長行換行](elements/text.md)。

`Code` 預設使用等寬字型；`Text` 預設使用無襯線字型。

兩者皆可接收游標清單。行號與欄號均從 1 開始。`"bar"` 游標標示插入點，`"block"` 游標預設覆蓋下一個字元。設定 `color`、`width` 或 `radius` 即可自訂任一種游標形狀。

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## 修補與編輯

`CodeStyle`、`CodeTheme` 與 `CodeSpan` 為其同名建構子所回傳的記錄型別名稱。`Text.edit` 與 `Code.edit` 預設持續時間為 `0s`。摺疊與展開預設為 `100ms`，其他計時方法預設為 `300ms`。設定 `ease` 可變更計時編輯的節奏，其預設值為 `"spring"`。

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

在 `Text` 或 `Code` 上使用 `edit(text, font=...)` 可在時間軸上替換其內容；使用 `edit(font=...)` 則可變更字型並保留目前文字。若文字由訊號驅動，請將字型繫結至訊號以隨時間變更。`Code` 會以目前的程式語言對替換內容進行語法突顯。使用 `selection.edit(code=...)` 可替換原始碼範圍，或將 unified diff 字串傳入 `code.patch(patch=...)`。這兩種方法都支援透過 `src=...` 傳入替換檔或修補檔以取代行內內容。當 diff 包含多個檔案的變更時，請指定 `file`。

* `type` 會保留變更區段的共同前綴，退格刪除至第一個差異處，再輸入替換內容。
* `morph` 會移動保留下來的文字，並淡入或淡出進入或離開的字元。

`EditAnimation` 的值為 `"type" | "morph"`。計時方法可接收如 `"linear"` 或 `"smooth"` 等 `Easing`。

## 選取範圍

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` 需要一個選擇器且必須有唯一比對結果。`ranges` 會回傳所有比對結果（可能為空）；`occurrence` 僅可用於 `range`。

| 選擇器 | 意義 |
| --- | --- |
| `name="WorkQueue.push"` | 完整限定的宣告名稱；若簡短名稱本身唯一亦可適用。 |
| `level=2` | 語法深度。 |
| `line=24, end_line=28` | 原始碼行區間。 |
| `line=24, column=8, length=5` | 單一原始碼行內的文字。 |
| `character=120, length=8` | 全域字元位移處的文字。 |
| `regex="return [0-9]+", occurrence=2` | 正規表示式比對結果；若正規表示式包含大括號請使用原始字串。 |
| `within=code.range(name="WorkQueue")` | 將另一個選擇器限制在此區間內。 |

行號、欄號、字元與出現次數皆從 1 開始。`end_line` 選擇器包含該行；回傳的 `CodeRange` 端點則為左閉右開（不含結束端點）。繫結的範圍屬於單一檢視／修訂版本。執行修補後請重新查詢；行內鏈式呼叫會在放置動畫時解析。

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

第一組摺疊與展開預設使用 `"collapse"` 與 `"expand"`。隨著下方程式碼行移動，主體的可見高度會隨之改變。第二組則使用 `"fade"` 對版面配置進行交叉淡入淡出。您也可以嘗試設定 `alternate = "morph"`，以移動保留下來的文字並淡化變更的片段。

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

摺疊會獨立作用於單一作用域。行或正規表示式選取範圍會選擇包含該選取的最內層作用域。相同的動畫選項也適用於 `code.fold(range=selection)` 與 `code.unfold(range=selection)`。

`CodeStyle` 支援填充色、背景、不透明度、粗體、斜體、底線與刪除線；`CodeTheme` 套用具名擷取規則；`CodeSpan` 則覆寫明確指定的原始碼範圍，較後套用的區間會覆蓋前者。`code.select()` 可清除選取範圍；`code.style(spans=[])` 可清除區間樣式覆寫。

在 `CodeTheme` 上設定 `selection` 可控制選取突顯的顏色與透明度，設定 `selection_radius` 則可控制其圓角半徑。使用 `code.style(theme=..., duration=...)` 可在範圍處於選取狀態時為任一變更製作動畫。設定 `inactive_opacity=1` 可讓周圍程式碼維持完全不透明。

行號與作用域指示器預設為隱藏，可使用 `code.style(line_numbers=true, scope_indicators=true)` 透過動畫顯示。作用域的摺疊箭頭會隨摺疊狀態旋轉。由訊號擁有的屬性必須透過其輸入變更，而非透過第二個樣式或修補寫入器修改。

內建支援語言：Ebi、Python、Rust、JavaScript、TypeScript、TSX、C/C++、JSON、Bash、TOML、YAML、SQL 與純文字。顯示無效的程式碼時仍會保持可見，並附上語法診斷訊息。
