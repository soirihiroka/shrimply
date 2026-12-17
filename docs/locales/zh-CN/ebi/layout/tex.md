# 数学公式

`Tex` 借助 [RaTeX](https://github.com/erweixin/RaTeX) 与 [KaTeX 语法](https://katex.org/docs/supported)在 [Box](../layout.md) 中排版数学符号。

```ebi-demo-open
let equation = <Tex font_size={24pt} x_align={Align.Center} y_align={Align.Center}>
    \mathbf{A} = \begin{pmatrix} x^2 & \alpha \\ \beta & \frac{1}{2} \end{pmatrix}
</Tex>
equation.write(duration=750ms)
equation.select(part=r"\\alpha", color=Color("blue2"), duration=350ms)
wait(350ms)
equation.edit(r"\\sqrt{y_1}", part=r"\\alpha", duration=900ms)
wait(650ms)
```

## 排版与字体

- 直接在 `<Tex>...</Tex>` 的 XML 标签体中编写多行 LaTeX。传入字符串表达式时，请使用原始字符串（`r"..."`）以保持花括号字面含义，并将每个 LaTeX 反斜杠双写，例如 `Tex(r"\\sum_{i=1}^n i")`。
- `Tex` 默认使用块级展示样式（`display=true`）。行内公式请用 `$...$` / `\(...\)` 包裹或传入 `display=false`。
- `font_size` 缩放公式大小，`color` 设置公式字色，`fill`、`padding` 和对齐属性用于配置外层 `Box`。
- 可为未指定样式的字形将 `font` 设为 `"math"`（默认）、`"serif"`、`"sans-serif"` 或 `"monospace"`，将 `font_weight` 设为 `400`（常规）或 `700`（粗体）。`\mathcal{F}` 和 `\mathbb{R}` 等显式 LaTeX 命令始终使用其专用符号字体。

## 选择与编辑片段

- 调用 `equation.select(part=r"\\alpha", color=Color("blue2"))` 为完整子表达式（如 `x^2`、`\alpha` 或 `\frac{1}{2}`）着色，调用 `equation.select()` 清除高亮。传入 `occurrence=2` 可定位源码顺序中的第二个匹配项。
- 调用 `equation.edit(new_formula)` 替换整个表达式，或添加 `part=...`（以及可选的 `occurrence=...`）仅替换单个片段。未变化的片段会平滑滑向重排后的位置，定界符会连续调整大小，新内容在移除内容淡出后淡入，且任何当前选区都会自动清除。

## 跨编辑匹配项

向 `equation.edit(...)` 传入 `matches=[{from=..., to=...}]`，以指定新旧公式之间各项的对应关系。普通字符串选中首次出现；`{part="x", occurrence=2}` 选中指定次序的出现。两侧匹配的片段必须可见、完整且互不重叠：

```ebi-scene
../scenes/tex_matching.ebi
```
