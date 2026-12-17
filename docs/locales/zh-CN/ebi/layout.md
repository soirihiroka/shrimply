# 布局

`Box` 是 Ebi 通用的布局容器与圆角矩形。它使用 flexbox 流排列子元素，裁剪并滚动溢出内容，并与[文本与字体](layout/text.md)、[代码](code.md)和[数学公式（TeX）](layout/tex.md)共享排版、溢出与尺寸工具类。

关于盒子的表面材质（`Material.*`）和 GPU 像素 `Effect`，请参阅[材质与效果](graphics/materials-and-effects.md)。如需使用同样的流模型在时间轴上编排动作，请参阅[动画](animation.md)。

```ebi-demo-open
fn tiles(): List<Element> {
    return [
        <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-purple3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-orange3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-green3/>,
    ]
}

let row_count = 4
let label_height = 15pt
let section_gap = 5pt

fn caption(label: String): Element {
    return <Text text-sm height={label_height} fill="light1">{label}</Text>
}

mut compression = 0
sig row_width = 100% - 42% * compression
sig row_height = 32pt - 6pt * compression
sig column_width = 100% - 18% * compression
sig column_height = row_count * row_height + (row_count - 1) * (label_height + 2 * section_gap)

<Box w-94% h-244 p-10 gap-12 flex-row items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Box w-70% shrink-0 flex-col gap={section_gap}>
        {caption("Fixed gap")}
        <Box width={row_width} height={row_height} p-6 flex-row gap-10 items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space between")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-between items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space around")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-around items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Row growth")}
        <Box width={row_width} height={row_height} p-6 gap-10 flex-row rounded-8 bg-dark3>
            <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>
            <Box basis-48 grow h-full rounded-5 bg-purple3/>
            <Box basis-52 flex_grow={2} h-full rounded-5 bg-orange3/>
            <Box w-26 h-full shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
    <Box grow flex-col gap={section_gap}>
        {caption("Column growth")}
        <Box width={column_width} height={column_height} p-6 gap-6 flex-col items-center rounded-8 bg-dark3>
            <Box w-26 h-18 shrink-0 rounded-5 bg-blue3/>
            <Box w-26 basis-60 grow rounded-5 bg-purple3/>
            <Box w-26 basis-60 flex_grow={2} rounded-5 bg-orange3/>
            <Box w-26 h-18 shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
</Box>

wait(450ms)
animate(compression, to=1, duration=1100ms, ease="smootherstep")
wait(450ms)
animate(compression, to=0, duration=1100ms, ease="smootherstep")
```


## 排列子元素

普通的 `Box` 是透明的，会填满可用宽度，并垂直堆叠子元素。添加 `flex-row`（或 `flex`）切换为水平弹性流，添加 `flex-col` 切换为垂直弹性流。未显式指定宽度的弹性容器会收缩以适应其内容；若需占满父容器宽度，请添加 `w-full`。

| 工具类或属性 | 效果 |
| --- | --- |
| `flex-row`（`flex`）、`flex-col` | 水平或垂直弹性方向（`flex_direction`）。 |
| `gap-8`、`p-16` | 子元素间距（`gap`）或盒子内边距（`padding`）。 |
| `items-start`、`items-center`、`items-end` | 交叉轴对齐（`align={Align.Center}`）。 |
| `justify-start`、`justify-center`、`justify-end`、`justify-between`、`justify-around` | 主轴分布（`justify={Justify.SpaceBetween}`）。 |
| `grow`、`grow-0`、`shrink`、`shrink-0`、`basis-80`、`flex-1`、`flex-none` | 主轴上的增长、收缩与初始尺寸（`flex_grow`、`flex_shrink`、`flex_basis`）。 |
| `flex-wrap` | 空间不足时将子元素折行到新行（`wrap=true`）。 |

## 尺寸、对齐与位置

```ebi-demo-open
fn tile(width: Length, color: Color): Element {
    return <Box width={width} h-26 shrink-0 rounded-5 fill={color}/>
}

mut wrap_width = 100%

<Box w-94% p-12 gap-7 flex-col items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Text text-sm fill="light1">Fixed, growing, and percentage widths</Text>
    <Box w-full h-42 p-6 gap-6 flex-row rounded-8 bg-dark3>
        <Box w-66 h-full shrink-0 rounded-5 bg-blue4 flex-row items-center justify-center>
            <Text text-sm fill="light1">66pt</Text>
        </Box>
        <Box basis-48 grow h-full rounded-5 bg-purple4 flex-row items-center justify-center>
            <Text text-sm fill="light1">Grow</Text>
        </Box>
        <Box w-28% h-full rounded-5 bg-green5 flex-row items-center justify-center>
            <Text text-sm fill="light1">28%</Text>
        </Box>
    </Box>
    <Text text-sm fill="light1">Wrapping fixed-width tiles</Text>
    <Box width={wrap_width} p-6 gap-6 flex-row flex-wrap rounded-8 bg-dark3>
        {tile(50pt, Color("blue3"))}
        {tile(66pt, Color("purple3"))}
        {tile(42pt, Color("orange3"))}
        {tile(58pt, Color("green3"))}
        {tile(46pt, Color("red3"))}
        {tile(62pt, Color("yellow3"))}
    </Box>
</Box>

wait(600ms)
animate(wrap_width, to=55%, duration=900ms, ease="smootherstep")
wait(600ms)
animate(wrap_width, to=100%, duration=900ms, ease="smootherstep")
```

- `w-240` 和 `h-100` 以点（pt）为单位设置尺寸。`w-full` 和 `h-full` 会扩展至父元素内容盒（顶层则为画布）的 `100%`；在水平弹性行中添加 `shrink-0` 可防止收缩。诸如 `w-28%` 的百分比工具类也可直接用于标签。
- `x_align={Align.Center}` 和 `y_align={Align.End}` 将元素锚定在其槽位中，`position={[x, y]}` 则按长度或百分比偏移元素。
- `absolute`（`position_mode="absolute"`）在不占用父元素流空间的情况下叠加元素（默认为 `relative`）。
- 调用 `bg(Color("dark5"))`（包括使用响应式 `sig` 颜色）可设置场景背景色；在 Shrimply 中叠加到下层轨道时，可使用 `bg(Color("transparent"))` 实现透明合成。

## 样式工具类

XML 标签支持简洁的工具属性，可直接展开为带类型的元素参数。显式属性 `name={value}` 始终覆盖工具类的默认值。

| 类别 | 工具类 | 展开为 |
| --- | --- | --- |
| 表面预设 | `card`、`raised`、`pill`、`suggested`、`destructive` | 预配置的 `radius`、`fill` 和 `padding`（`card` = `card_bg_dark` 上的 12pt 圆角与内边距；`pill` = 全圆角 + 8pt 内边距）。 |
| 圆角半径 | `rounded-none`、`rounded-sm`（4pt）、`rounded`（8pt）、`rounded-lg`（12pt）、`rounded-xl`（18pt）、`rounded-full`、`rounded-N` | 以点为单位的 `radius`（或 `"full"`）。在 `Box` 上配合 `corner_style="continuous"` 可获得超椭圆（squircle）圆角。 |
| 填充与渐变 | `bg-COLOR`、`bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | 纯色 `fill` 或 `LinearGradient`；参见[颜色与渐变](graphics.md#linear-gradients)。 |
| 边框 | `border`（1pt）、`border-N`、`border-COLOR` | 以点为单位的 `border_width` 以及 `border_color`。 |
| 尺寸与间距 | `w-N`、`w-N%`、`w-full`、`h-N`、`h-N%`、`h-full`、`basis-N`、`p-N`、`gap-N` | `width`、`height`、`flex_basis`、`padding` 和 `gap`。 |
| 排版 | `text-sm`（12pt）、`text-base`（16pt）、`text-lg`（20pt）、`text-xl`（24pt）、`title`（32pt）、`text-COLOR` | `font_size` 和文本 `fill`；参见[文本与字体](layout/text.md)。 |
| 换行与溢出 | `whitespace-*`、`wrap-*`、`overflow-*`、`overflow-x-*`、`overflow-y-*` | 文本换行与滚动裁剪规则。 |

## 溢出与滚动

在 `Box` 上设置 `overflow`（或 `overflow_x` 与 `overflow_y`）即可裁剪子元素并制作滚动偏移动画：

- `"auto"`：内容溢出时显示滚动条
- `"scroll"`：始终显示滚动条
- `"hidden"`：裁剪内容并以编程方式滚动，不显示滚动条
- `"visible"`：允许子元素超出盒子边界（两个轴必须同为 `"visible"`）

```ebi-demo-open
fn Row(label: String, color: String): Element {
    return <Box shrink-0 p-12 rounded-lg fill={Color(color)}>
        <Text text-lg>{label}</Text>
    </Box>
}

let viewport = <Box w-54% h-52% flex-col p-10 gap-8 rounded-xl bg-card_bg_dark
    overflow-y-auto x_align={Align.Center} y_align={Align.Center}>
    {Row("01 · Start", "blue4")}
    {Row("02 · Keep going", "purple4")}
    {Row("03 · Almost there", "green5")}
    {Row("04 · End", "orange5")}
</Box>
viewport
wait(400ms)
viewport.scroll_to(y=100%, duration=1.3s, ease="smootherstep")
wait(400ms)
viewport.scroll_to(y=0%, duration=1.3s, ease="smootherstep")
```

```ebi-signature
view.scroll_to(
    to?: List<Length, 2> | List<Percent, 2>,
    x?: Length | Percent, y?: Length | Percent,
    line?: Number, range?: CodeRange,
    align: "nearest" | "start" | "center" | "end" = "nearest",
    duration: Duration = 300ms, ease: Easing = "spring"
): Animation
```

传入 `to` 可同时滚动两个轴，传入 `x` 或 `y` 滚动单个轴，在[代码](code.md)块上还可传入 `line` / `range`（行号从 1 开始）。在多个视图上绑定 `scroll={offset}` 并用 `animate(...)` 驱动 `offset`，即可实现同步滚动。

## 附着与布局查询

使用 `Attach` 可让标注、徽章或标签在目标元素移动、缩放或旋转时始终锚定在其上：

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])` 根据 `card` 布局和旋转后的轴对齐边界（不含溢出子元素），将 `badge` 的底边中点置于 `card` 顶边中点上方 6 点处，并同时挂载两个元素。将 `child.position` 保持为零，通过对 `offset` 做动画来实现相对位移。查看将 `Attach` 与平移 2D 摄像机结合的实时示例，请参阅[2D 与 3D 场景](elements/scenes.md#2d-scenes-and-cameras)。

如需在挂载前查询静态初始布局几何信息（不含动画轨道）：

| 函数 | 返回值 |
| --- | --- |
| `element_bounds(item, within=group)` | 相对于画布中心的 `{min, max}` 点。 |
| `element_anchor(item, at=[50%, 50%], within=group)` | `item` 边界上按百分比锚定的坐标点。 |
| `local_to_world(item, point, within=group)` | 将 `item` 的局部坐标（`Box` 以左上角为原点）映射为画布坐标。 |
| `world_to_local(item, point, within=group)` | 从画布坐标反向映射回 `item` 的局部坐标。 |

省略 `within` 时，将独立对 `item` 进行布局计算。
