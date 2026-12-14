# 快速入门

Ebi（**Expression-based Interpreter**，基于表达式的解释器）是 Shrimply 用于程序化动态图形与属性表达式的语言。

```ebi-demo-open
let remote_fonts = reflect(false, label="Remote font")
let sans = remote_fonts ? Font(["Noto Sans JP", "sans-serif"]) : Font(["sans-serif"])
let greeting = reflect("Hello World")
let title = <Text font={sans} font_size={72pt} font_weight={650} fill="light1">{greeting}</Text>

let seed = 51

fn launch_position(rng: Random): List<Percent, 2> {
    let side = rng.choose(0, [-1, 1])
    let x = rng.integer(1, min = 30, max = 55) * 1%
    let offscreen_y = 120%
    return [side * x, offscreen_y]
}

let blue_rng = Random(seed)
let orange_rng = Random(seed + 1)
let paper_rng = Random(seed + 2)
let green_rng = Random(seed + 3)
let eggshell_rng = Random(seed + 4)
let blue_start = launch_position(blue_rng)
let orange_start = launch_position(orange_rng)
let paper_start = launch_position(paper_rng)
let green_start = launch_position(green_rng)
let eggshell_start = launch_position(eggshell_rng)

let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("blue1").alpha(32%))
let paper = Material.paper(color = Color("light2"), grain = 0.7)
let eggshell = Material.eggshell(color = Color("purple1"))
let marble = Material.marble(color = Color("green1"), vein = Color("green5"), contrast = 0.65, scale = 0.7)
let hatches = Material.hatches(color = Color("orange5").alpha(80%))
let rest_radius = 40pt
mut tonal_radius = rest_radius
let blue = <Box position={blue_start} w-126 h-126 rounded-32 corner_style="continuous" material={glass}
    x_align={Align.Center} y_align={Align.Center}/>
let orange = <Box position={orange_start} w-150 h-84 radius={tonal_radius}
    fill="orange1" material={hatches} rotation={-24deg} x_align={Align.Center} y_align={Align.Center}/>
let sheet = <Box position={paper_start} w-114 h-66 rounded-2 material={paper}
    rotation={24deg} x_align={Align.Center} y_align={Align.Center}/>
let green = <Box position={green_start} w-96 h-96 rounded-full material={marble}
    x_align={Align.Center} y_align={Align.Center}/>
let painted = <Box position={eggshell_start} w-92 h-68 rounded-10 material={eggshell}
    x_align={Align.Center} y_align={Align.Center}/>

let shapes = [painted, orange, sheet, green]
shapes.fade_out(duration = 0s)
# Draw the lens above the shapes and keep the title above the lens.
blue.fade_out(duration = 0s)

title.write(duration = 800ms)
wait(550ms)
title.edit("Hello Ebi!", animation = "type", duration = 550ms)

wait(100ms)
if remote_fonts {
    let fonts = [
        Font(["Lobster", "sans-serif"]),
        Font(["Playfair Display", "serif"]),
        Font(["Bricolage Grotesque", "sans-serif"]),
        Font(["Rubik", "sans-serif"])
    ]
    for font in fonts {
        title.edit(font = font)
        wait(100ms)
    }
    title.edit(font = sans)
} else {
    wait(400ms)
}
wait(80ms)

let longest_flight = 880ms
let stagger = 80ms

fn toss(shape: Element, start: List<Percent, 2>, rng: Random, delay: Duration): Animation {
    let flight = rng.integer(3, min = 720, max = longest_flight / 1ms) * 1ms
    let end_x = -start[0] * rng.integer(4, min = 7, max = 11) / 10
    let apex = rng.number(5, min = -32%, max = -15%)
    let turn = rng.number(6, min = -100deg, max = 100deg)
    # Short time handles leave more of the flight near the apex.
    let distance = end_x - start[0]
    let handle_time = flight / 16
    let lift = (apex - start[1]) * 4 / 3
    let path = Curve(keys = [
        Keyframe(time = 0s, value = start, tangents = "manual",
            handle_out = {
                time = handle_time,
                value = [distance / 4, lift]
            }),
        Keyframe(time = flight, value = [end_x, start[1]], tangents = "manual",
            handle_in = {
                time = -handle_time,
                value = [-distance / 8, lift]
            })
    ])
    return <Animation offset={delay}>
        {shape.fade_in(duration = 0s)}
        {shape.move_to(path)}
        {shape.rotate_to(turn, duration = flight, ease = "linear")}
        <Animation offset={flight}>
            {shape.fade_out(duration = 0s)}
        </Animation>
    </Animation>
}

<Animation duration={longest_flight + 3 * stagger}>
    {toss(painted, eggshell_start, eggshell_rng, 0ms)}
    {toss(orange, orange_start, orange_rng, stagger)}
    {toss(sheet, paper_start, paper_rng, 2 * stagger)}
    {toss(green, green_start, green_rng, 3 * stagger)}
    {toss(blue, blue_start, blue_rng, 2 * stagger)}
    <Animation offset={stagger} flow="sequence">
        {animate(tonal_radius, to = 12pt, duration = 230ms)}
        {animate(tonal_radius, to = rest_radius, duration = 430ms)}
    </Animation>
</Animation>
wait(290ms)
title.uncreate(duration = 700ms)
wait(200ms)
```

## 在演练场中试用

- 使用 **Greeting** 控件更改开场文本，或修改 `title.edit("Hello Ebi!", ...)` 中的替换字符串。
- 切换 **Remote font** 以下载并在标题上循环切换网页字体。
- 更改 `seed` 以生成另一组可复现的发射方向、抛物线轨迹和旋转角度。
- 调整 `glass` 中 `Color("blue1").alpha(32%)` 的透明度，以改变蓝色透镜对后方经过形状的着色强度。

## 本场景使用的特性

- **反射输入与动画变量：** `reflect(...)` 会将 **Remote font**（带有显式 `label`）和 **Greeting**（根据变量名 `greeting` 自动生成标签）暴露给演练场和 Shrimply 检查器，而 `mut tonal_radius` 则在飞行途中动态驱动橙色形状的圆角半径。请参阅[变量](variables.md)。
- **确定性随机：** `Random(seed)` 能在多次渲染之间生成可复现的位置、时长和旋转角度。请参阅[随机值](types.md#random-values)。
- **元素与表面材质：** `<Text>` 和 `<Box>` 元素将 XML 标签语法与 `Material.glass`、`Material.hatches`、`Material.paper`、`Material.eggshell` 和 `Material.marble` 结合在一起。请参阅[表面材质](elements/box.md#surface-materials)。
- **曲线与时间轴编排：** `toss(...)` 会构建一条由多个 `Keyframe` 组成的手动切线 `Curve`，并返回一个可在固定时间窗口内并行错峰复用的 `<Animation>` 组。请参阅[曲线](types/curves.md)和[动画](animation.md)。

## 在 Shrimply 中使用

将脚本保存为 `hello.ebi`，然后将其拖到视频轨道上。保存文件时会自动重新加载该片段，反射输入也会显示在检查器中。如需从终端检查或渲染场景，请参阅 [Ebi CLI](cli.md)。

## 延伸阅读

1. [语法](syntax.md) — 语句、条件分支、`match`、循环、模块与 XML 标签调用。
2. [变量](variables.md) — `let`、`mut`、`sig` 与 `reflect(...)` 输入。
3. [函数](functions.md) — 能力、部分应用、带守卫的子句与 GPU 函数。
4. [数据类型](types.md) — 单位、集合、DataFrame、SQL、颜色、曲线与纹理。
5. [元素](elements.md)与[动画](animation.md) — 布局、媒体、图表、3D 场景与时间轴编排。
