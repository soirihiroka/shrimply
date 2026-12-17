# 文本

`Text` 用于渲染带样式的多行排版，可参与 [Box 布局](../layout.md)，并支持带动画的内容编辑、字体切换以及可见光标。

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


## 换行与空白字符

`Text` 默认采用 `whitespace-normal`（而[代码](../code.md)默认采用 `whitespace-pre`）。可直接将工具类应用到 `Text`、从外层 `Box` 继承，或绑定 `white_space={mode}` 动态切换：

| 工具类 | 空格与制表符 | 显式换行 | 在盒子边缘换行 |
| --- | --- | --- | --- |
| `whitespace-normal` | 折叠 | 折叠 | 是 |
| `whitespace-pre-wrap` | 保留 | 保留 | 是 |
| `whitespace-pre-line` | 折叠 | 保留 | 是 |
| `whitespace-nowrap` | 折叠 | 折叠 | 否 |
| `whitespace-pre` | 保留 | 保留 | 否 |

添加 `wrap-anywhere` 或 `wrap-break-word`（`overflow_wrap`）可折断超出固定宽度的长词，添加 `overflow-x-hidden` 可裁剪水平溢出。

## 字体与字重

- `Font(["Bricolage Grotesque", "sans-serif"])` 指定按顺序回退的字体栈，支持系统已安装字体、内置字体、远程 Google Fonts 或相对字体文件路径。`Text` 默认使用 `Font(["sans-serif"])`；[代码](../code.md)默认使用 `Font(["monospace"])`。
- 设置 `font_size={24pt}`（或 `text-sm`、`text-base`、`text-lg`、`text-xl`、`title`）以及 `font_weight={650}`（`1` 到 `1000`，默认 `400`；可变字体会平滑插值中间字重）。
- 设置 `fill="light1"`、`text-blue2` 或[线性渐变](../graphics.md#linear-gradients)。

## 文本编辑与光标

使用 `.edit(...)` 在时间轴上替换 `Text` 元素的字符串或 `Font`，并附加 `TextCursor` 值以显示一个或多个从 1 开始计数的 `(row, column)` 光标：

```ebi-demo-open
let line = <Text font_size={28pt} font_weight={650} fill="light1"
    x_align={Align.Center} y_align={Align.Center}>Draft cut</Text>
line
wait(450ms)
line.edit("Draft timeline", animation="type", duration=650ms)
wait(450ms)
line.edit("Final timeline", animation="morph", duration=650ms)
wait(500ms)
```

```ebi-signature
text.edit(
    text?: String,
    font?: Font,
    animation: "morph" | "type" = "morph",
    duration: Duration = 0s,
    ease: Easing = "spring"
): Animation

TextCursor(
    row: Number,
    column: Number,
    shape: "bar" | "block" = "bar",
    color?: Color,
    width?: Length,
    radius?: Length
): TextCursor
```

- `"type"` 保留公共前缀，退格删除至第一处差异，再逐字键入新字符。
- `"morph"` 将保留的字符平移至新位置，同时对新增和移除的字符执行淡入淡出。
- 不传 `text` 而调用 `line.edit(font=new_font)` 可原地切换字体（若文本本身由信号驱动，请绑定 `font={sig_font}`）。
- 可在 `Text` 或[代码](../code.md)上传递 `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]`（`"bar"` 标记插入点；`"block"` 覆盖字符单元）。
