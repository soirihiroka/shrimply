# 文本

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

在换行规则变化时，面板会持续变窄和变宽。请注意 *First* 后面的空格、*Second* 前面的换行符，以及长单词在哪里断开。

三引号会保留换行符和空格。调用 `.trim()` 可去除字符串两端的空白字符。当希望将花括号视为字面文本时，请使用 `r"""`。

## 选择换行规则

`Text` 默认使用 `whitespace-normal`。将该工具类应用于文本或其父级 `Box`，或绑定 `white_space={mode}` 以在动画过程中更改规则。

| 工具类 | 空格和制表符 | 显式换行符 | 在 Box 边缘换行 |
| --- | --- | --- | --- |
| `whitespace-normal` | 折叠 | 折叠 | 是 |
| `whitespace-pre-wrap` | 保留 | 保留 | 是 |
| `whitespace-pre-line` | 折叠 | 保留 | 是 |
| `whitespace-nowrap` | 折叠 | 折叠 | 否 |
| `whitespace-pre` | 保留 | 保留 | 否 |

使用 `wrap-anywhere` 或 `wrap-break-word` 可以在固定宽度溢出时断开长单词。要裁剪溢出部分，请使用 `overflow-x-hidden`。[代码](../code.md) 默认使用 `whitespace-pre`，并在行发生换行时保留源码行号。

## 选择字体

设置 `font_size={24pt}` 和 `font={Font(["sans-serif"])}` 来选择字体族和字号。

设置 `font_weight={650}` 可使文本更粗。字重范围为 1 到 1000，默认值为 400。可变字体可以使用其命名样式之间的字重值。
