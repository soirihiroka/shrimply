# Box 与布局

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

随着容器尺寸变化，`gap-10` 会使第一行各方块之间保持 10 点的间距。`justify-between` 会将可用空间分配在各个方块之间；而使用 `justify-around` 时，外侧边缘的间距是方块之间间距的一半。

在拉伸示例中，蓝色和绿色方块使用 `shrink-0` 保持主轴尺寸不变。紫色和橙色方块从各自的 `basis-*` 尺寸出发，并在空间不足时收缩；当有富余空间可以拉伸时，橙色方块占用的额外空间是紫色方块的两倍。这在行布局中会改变宽度，在列布局中会改变高度。

使用[动画](../animation.md)来编排动作的播放时机，其间距和内边距均以时长为单位。

## 排列子元素

`Box` 默认是透明的，并会垂直堆叠其子元素。普通的 `Box` 会占满可用宽度，高度则由子元素决定。使用 `flex-row` 可启用水平弹性流式布局，使用 `flex-col` 则启用垂直弹性流式布局。未设置宽度的弹性容器会在可用宽度内自适应其内容大小；添加 `w-full` 可使其填满该空间。

| 常用属性 | 效果 |
| --- | --- |
| `gap-8`、`p-16` | 在子元素之间或内容周围添加间距。 |
| `items-start`、`items-center`、`items-end` | 在交叉轴方向上对齐子元素。 |
| `justify-start`、`justify-center`、`justify-end`、`justify-between`、`justify-around` | 沿主轴方向分布子元素。 |
| `grow`、`shrink`、`basis-80` | 控制子元素如何使用可用空间。 |
| `flex-wrap` | 当子元素空间不足时自动换行或换列。 |

## 设置元素尺寸与位置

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

第一个方块保持 66 点的宽度；第二个方块以 48 点为基准尺寸，并拉伸填满剩余空间；第三个方块初始占该行内容宽度的 28%。在第二行中，随着容器变窄，`flex-wrap` 会将方块移至新行。

使用 `w-240` 或 `h-100` 以点为单位设置尺寸。与 Tailwind 类似，`w-full` 是 `width={100%}` 的简写，它会使用父元素扣除内边距后的内容宽度，对于顶层元素则使用画布宽度。在弹性行中，元素可能会收缩以与同级元素共享空间；若元素必须保持完整宽度，请使用 `shrink-0`。

使用 `width={60%}` 设置其他百分比宽度，或使用 `h-full` 填满父元素设定的高度。显式属性会覆盖工具类。

使用 `x_align={Align.Center}` 或 `y_align={Align.End}` 对齐元素自身，使用 `position={[x, y]}` 对其进行偏移。带有 `absolute` 的子元素可以覆盖在同级元素上方，而不占用流式布局空间。如需带裁剪的可滚动容器，请参阅[滚动](#scrolling)。

## 表面材质

`Box` 除常规布局属性外，还支持传入 `material`。`corner_style="continuous"` 可柔化每条直边向圆角的过渡效果。

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("yellow1").alpha(24%))
let press_example = <Box w-full h-108 rounded-18 corner_style="continuous" fill="purple5"/>
let highlight = sheen(sweep = sweep, shade = Color("dark4"), shine = Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Press ripple</Text>
        {press_example}
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader = highlight)}/>
    </Box>
</Box>

<Animation flow="parallel">
    {press_example.ripple(tint = Color("purple1").alpha(85%), origin = [0.27, 0.58], grain = 0.65)}
    {animate(progress, to = 1, duration = 1.8s, ease = "linear")}
</Animation>
wait(350ms)
```

- `Material.glass` 会采样同一图层中先前绘制的内容，并对背景进行折射与模糊处理。高亮边缘和较暗倒角会根据着色背景的亮度做出响应。将 `blur` 设为高斯标准差（单位为点），将 `refraction` 设为最大弯曲度（单位为点），并通过修改着色的 Alpha 值来调整强度。
- `Material.shader` 会直接在容器表面运行 GPU 函数。绑定的 `sig` 参数会在信号变化时更新着色器。有关 `ShaderContext` 字段的说明，请参阅 [GPU 函数](../functions.md#gpu-functions)。

### 纸张

`Material.paper` 在平滑的纸面上呈现细腻的纤维与微弱的渐变噪点。通过 `color` 设置纸张基调，`grain`（0 到 1）设置纹理强度，`scale`（0.01 到 100）设置纹理大小。该表面质感会随容器一同移动和旋转。

将 `seed` 设为整数可生成可复现的纹理图案；小数种子则会混合相邻图案。下方的蓝色纸张将 `seed` 从 0 动画过渡到 2 再返回。

```ebi-demo-open
let white = Material.paper()
let blue = Color("blue1")
mut seed = 0
sig blue_paper = Material.paper(color = blue, seed = seed)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Paper</Text>
        <Box w-full h-144 rounded-4 material={white}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Blue paper</Text>
        <Box w-full h-144 rounded-4 material={blue_paper}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-144 rounded-4 material={Material.eggshell(color = blue)}/>
    </Box>
</Box>

animate(seed, to = 2, duration = 3s, ease = "linear")
animate(seed, to = 0, duration = 3s, ease = "linear")
```

### 蛋壳纹

`Material.eggshell` 为表面带来细腻的鹅卵石般颗粒质感，颗粒之下带有柔和的色调变化。右侧色样使用了与旁边纸张相同的蓝色。蛋壳纹同样支持 `color`、`grain` 和 `scale` 控制参数。

### 大理石

`Material.marble` 绘制带有柔和纹理脉络的石材效果。`color` 和 `vein` 默认使用 Adwaita 的 `light1` 和 `light5`。`contrast` 设置纹理对比度（0 到 1），默认值为 0.35；`scale` 设置图案大小（0.01 到 100），值越大纹理间距越宽。纹理脉络在容器移动或旋转时保持固定。

```ebi-demo-open
let cool = Material.marble(color = Color("blue1"), vein = Color("blue5"), contrast = 0.65)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-128 rounded-8 material={Material.marble()}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Blue marble</Text>
        <Box w-full h-128 rounded-8 material={cool}/>
    </Box>
</Box>
```

### 排线

`Material.hatches` 会在容器填充之上绘制交叠的细墨水笔触束。默认每 100 点绘制 50 条笔触，每条宽 0.45 点，方向围绕 `45deg` 变化。修改 `density` 可调整间距，修改 `width` 可调整粗细，修改 `length` 可缩放笔触束长度。`roughness` 在 0 到 1 之间改变笔触方向的离散度。设置 `crosshatch = false` 可仅绘制单一方向的排线。

```ebi-demo-open
let ink = Color("dark4").alpha(72%)
<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-128 rounded-8 fill="light2" material={Material.hatches(color = ink)}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">One main angle</Text>
        <Box w-full h-128 rounded-8 fill="light2"
            material={Material.hatches(color = ink, crosshatch = false)}/>
    </Box>
</Box>
```

## 涟漪效果

`box.ripple()` 会在容器上播放一次短暂的按压波纹效果。它从 `origin` 开始扩散（默认为中心点），使用 `[0, 0]` 表示左上角，`[1, 1]` 表示右下角。设置 `tint` 可更改颜色，设置 `grain=0` 可移除边缘噪点微光。

默认持续 `825ms`，采用 Android 的 `fast_out_slow_in` 按压曲线与线性释放曲线。设置 `duration` 可等比缩放两个阶段，或传入 `ease` 来控制整个效果的波纹缓动。缓动可以是诸如 `"linear"` 的名称，也可以是将归一化时间映射到 0 到 1 波纹进度的标量[曲线](../types/curves.md)。

## 滚动

在 `Box` 上设置 `overflow`（或 `overflow_x` 和 `overflow_y`）以裁剪子元素并动画控制滚动位置：

- `"auto"` — 内容溢出时显示滚动条
- `"scroll"` — 始终显示滚动条
- `"hidden"` — 裁剪内容并仅通过代码控制滚动
- `"visible"` — 允许子元素超出容器边界（两个轴都必须为 `"visible"`）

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

使用 `to` 同时指定双轴，使用 `x` 或 `y` 指定单轴，或配合[代码](../code.md)使用 `line` / `range`（行号从 1 开始）。在多个视图上设置 `scroll={offset}` 并通过 `animate(...)` 对 `offset` 进行动画处理，即可实现同步滚动。
