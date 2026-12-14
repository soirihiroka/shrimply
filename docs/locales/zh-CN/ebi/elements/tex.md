# Tex

`Tex` 用于在 Box 中排版数学公式。它使用 [RaTeX](https://github.com/erweixin/RaTeX)，并支持 [KaTeX 语法](https://katex.org/docs/supported)。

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

对于多行数学公式，请使用字面量标记体。在 Ebi 字符串中，为字符串添加 `r` 前缀以保留花括号，并为每个 LaTeX 反斜杠写两个反斜杠，例如 `Tex(r"\\sum_{i=1}^n i")` 。Ebi 默认使用独立公式样式（display style）。单个美元符号或 `\(…\)` 会选择行内样式（inline style）。使用 `display=false` 可显式设置行内样式。`font_size` 设置公式字号，`color` 设置公式颜色，`fill` 设置 Box 背景。内边距和对齐方式等 Box 选项将应用于整个公式。

将 `font` 设置为 `"math"`（默认值）、`"serif"`、`"sans-serif"` 或 `"monospace"`。`font_weight` 会选择最接近的内置字重，其中 `400` 为常规体，`700` 为粗体。这些设置适用于未指定样式的数学字形。未覆盖的符号会使用其标准数学字体，且内置的等宽字体仅有一种字重。请使用 `\mathcal{F}` 和 `\mathbb{R}` 等命令为单个符号设置样式。

使用 `.select(part=...)` 高亮显示数学片段，使用 `.select()` 清除高亮。向 `.edit(...)` 传入新公式可替换整个公式，或添加 `part=` 来替换单个片段。`occurrence=2` 用于定位源码顺序中第二个匹配的片段。请选择完整的片段，例如 `x^2`、`\alpha` 或 `\frac{1}{2}`。编辑时，未更改的片段会在公式重新排版时保持在一起。定界符会随公式大小自动调整，新替换的内容会在旧内容淡出后淡入。执行编辑会清除当前选区。
