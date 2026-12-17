# 代码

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


可将内联代码作为字面 XML 标签体传入，或搭配 `lang="..."` 通过 `code={source}` 传入，也可通过 `src="file.py"` 加载相对于场景的文件。设定固定尺寸后即可[滚动](layout.md#overflow-and-scrolling)或[长行换行](layout/text.md#wrapping-and-whitespace)；有关 `TextCursor` 选项，请参阅[文本与字体](layout/text.md#text-editing-and-cursors)。

内置语言：Ebi、Python、Rust、JavaScript、TypeScript、TSX、C/C++、JSON、Bash、TOML、YAML、SQL 以及纯文本。

## 补丁与编辑

```ebi-signature
code.edit(text?: String, font?: Font, animation: "morph" | "type" = "morph"): Animation
code.patch(patch?: String, src?: String, animation: "morph" | "type" = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: "morph" | "type" = "morph",
               file?: String): Animation
```

- 替换整个代码块（`code.edit`）、选定范围（`selection.edit`），或应用统一格式 diff（`code.patch`，传入 `src="..."` 从磁盘读取，传入 `file="..."` 处理多文件 diff）。
- `"type"` 退格删除至第一处差异后再输入替换文本；`"morph"` 移动保留的词元并对增删文本执行交叉淡入淡出。
- `edit` 默认耗时 `0s`；`patch` 默认耗时 `300ms`，缓动为 `ease="spring"`。

## 选择范围

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` 要求唯一匹配（可用 `occurrence` 消除歧义）；`ranges` 返回所有匹配项。行、列、字符位置和出现次数均从 1 开始计数（`end_line` 为闭区间）。应用 `patch` 后请重新查询范围。

| 选择器 | 匹配目标 |
| --- | --- |
| `name="WorkQueue.push"` | 按限定名称或唯一的简短名称匹配声明。 |
| `level=2` | 语法树深度。 |
| `line=24, end_line=28` | 包含起止行的行区间。 |
| `line=24, column=8, length=5` | 单行内的区间。 |
| `character=120, length=8` | 全局字符偏移与长度。 |
| `regex=r"return [0-9]+", occurrence=2` | 正则表达式匹配。 |
| `within=code.range(name="WorkQueue")` | 将另一个选择器限定在某个外层范围内。 |

## 折叠与样式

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

- `fold` 和 `unfold` 默认耗时 `100ms`（作用于包含 `selection` 的最内层作用域）。
- `CodeStyle` 设置 `fill`、`background`、`opacity`、`bold`、`italic`、`underline` 和 `strike`；`CodeTheme` 配置捕获规则、`selection` 颜色、`selection_radius` 和 `inactive_opacity`；`CodeSpan` 覆盖显式范围。
- `code.select()` 清除高亮；`code.style(spans=[])` 清除片段覆盖。
