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

预览展示了一段 Vim 编辑序列。`v` 开始按字符选择，`l` 扩展选区，`:%s` 替换正则匹配项，`zc` 和 `zo` 分别折叠和展开 `summarize` 代码块。你可以在源码中修改 `replacement`，或尝试设置 `effect = "morph"`。

为内联源码指定 `lang`，并通过 `code={source}` 或直接作为 XML 标签体传入。使用 `src="file.py"` 可加载相对于场景源文件的外部文件。设置固定尺寸后即可实现[滚动](elements/box.md#scrolling)或[长行自动换行](elements/text.md)。

`Code` 默认使用等宽字体，`Text` 默认使用无衬线字体。

两者均支持传入光标列表。行号和列号均从 1 开始。`"bar"` 光标用于标记插入点，`"block"` 光标默认覆盖下一个字符。可通过设置 `color`、`width` 或 `radius` 来自定义任意一种光标形状。

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## 补丁与编辑

`CodeStyle`、`CodeTheme` 和 `CodeSpan` 分别是其同名构造函数返回的记录类型。`Text.edit` 和 `Code.edit` 默认耗时 `0s`。折叠与展开默认耗时 `100ms`。其他带时长的方法默认耗时 `300ms`。通过设置 `ease` 可更改带时长编辑的缓动节奏，默认值为 `"spring"`。

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

在 `Text` 或 `Code` 上调用 `edit(text, font=...)` 可在时间轴上替换其内容。调用 `edit(font=...)` 可在保留当前文本的同时更改字体。对于由信号驱动的文本，可将字体绑定到信号以使其随时间变化。`Code` 会以当前语言高亮显示替换后的代码。使用 `selection.edit(code=...)` 可替换指定源码范围，或将 unified diff 字符串传给 `code.patch(patch=...)`。这两种方法都支持通过 `src=...` 传入替换文件或补丁文件，以替代内联内容。当 diff 包含多个文件的更改时，请指定 `file`。

* `type` 保留变更片段的公共前缀，退格删除至首个差异处，然后键入替换文本。
* `morph` 平滑移动保留的文本，并对新增或移除的字符应用淡入淡出效果。

`EditAnimation` 的取值为 `"type" | "morph"`。带时长的方法接受诸如 `"linear"` 或 `"smooth"` 的 `Easing` 参数。

## 选择范围

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` 需要一个选择器且必须匹配唯一结果。`ranges` 返回所有匹配项（可能为空）；`occurrence` 仅适用于 `range`。

| 选择器 | 含义 |
| --- | --- |
| `name="WorkQueue.push"` | 限定声明名称；如果裸名称唯一，也可直接使用。 |
| `level=2` | 语法嵌套深度。 |
| `line=24, end_line=28` | 源码行区间。 |
| `line=24, column=8, length=5` | 源码行内的指定文本。 |
| `character=120, length=8` | 全局字符偏移量处的文本。 |
| `regex="return [0-9]+", occurrence=2` | 正则表达式匹配；若正则包含花括号，请使用原始字符串。 |
| `within=code.range(name="WorkQueue")` | 将另一个选择器限制在此区间内。 |

行号、列号、字符偏移量以及出现次数均从 1 开始。`end_line` 选择器包含该行本身；而返回的 `CodeRange` 结束端点为左闭右开（不包含结束位置）。绑定后的范围属于特定的视图/修订版本。应用补丁后需重新查询；内联链式调用会在放置动画时解析。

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

第一组折叠和展开默认使用 `"collapse"` 和 `"expand"`。随着下方代码行移动，主体的可见高度会随之变化。第二组使用 `"fade"` 对布局进行交叉淡入淡出。你可以尝试设置 `alternate = "morph"`，以移动保留文本并淡入淡出变更部分。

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

每次折叠仅独立作用于单个作用域。通过行号或正则表达式进行的选区会选中包含它的最内层作用域。相同的动画选项也适用于 `code.fold(range=selection)` 和 `code.unfold(range=selection)`。

`CodeStyle` 支持填充色、背景、不透明度、粗体、斜体、下划线和删除线；`CodeTheme` 应用命名捕获规则，而 `CodeSpan` 则覆盖指定的源码范围。后定义的跨度规则优先级更高。`code.select()` 用于清除选区；`code.style(spans=[])` 用于清除跨度样式覆盖。

在 `CodeTheme` 上设置 `selection` 可控制高亮颜色和透明度，设置 `selection_radius` 可控制其圆角半径。在选中某个范围期间，可使用 `code.style(theme=..., duration=...)` 为这两项变更添加动画过渡。设置 `inactive_opacity=1` 可使周围代码保持完全不透明。

行号和作用域指示器默认隐藏。可通过 `code.style(line_numbers=true, scope_indicators=true)` 以动画方式显示它们。作用域折叠箭头会随折叠状态旋转。由信号控制的属性必须通过其输入来修改，而不能使用第二个样式或补丁写入器。

内置支持语言：Ebi、Python、Rust、JavaScript、TypeScript、TSX、C/C++、JSON、Bash、TOML、YAML、SQL 以及纯文本。即使显示的代码存在语法错误，仍会保持可见并展示语法诊断信息。
