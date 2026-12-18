# 形状与图标

## 矢量路径

使用 `Path` 绘制折线、圆弧和闭合矢量图形。每个分段都从上一分段的终点开始：`{to = [x, y]}` 绘制直线，`{center = [cx, cy], sweep = angle}` 围绕 `center` 扫出一段圆弧（正角度为顺时针方向；`360deg` 绘制完整圆形）。

```ebi-demo-open
mut turn = 0.25

let ribbon = Path(
    position = [-145pt, 0pt],
    start = [-38pt, 34pt],
    segments = [
        { to = [-38pt, -12pt] },
        { center = [-19pt, -12pt], sweep = 180deg },
        { to = [0pt, 12pt] },
        { center = [19pt, 12pt], sweep = -180deg },
        { to = [38pt, -34pt] },
    ],
    width = 6pt,
    cap = "round",
    fill = LinearGradient(
        angle = 35deg,
        stops = [{ offset = 0, color = Color("blue2") }, { offset = 1, color = Color("green2") }]
    )
)

let arch = Path(
    position = [0pt, 0pt],
    start = [-32pt, 34pt],
    segments = [
        { to = [-32pt, -2pt] },
        { center = [0pt, -2pt], sweep = 180deg },
        { to = [32pt, 34pt] },
    ],
    closed = true,
    fill = LinearGradient(
        angle = 135deg,
        stops = [{ offset = 0, color = Color("purple2") }, { offset = 1, color = Color("purple4") }]
    )
)

let track = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }],
    closed = true,
    width = 6pt,
    fill = Color("dark2")
)
let sweep = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }, { center = [0pt, 0pt], sweep = 120deg }],
    width = 6pt,
    cap = "round",
    progress = turn,
    span = 0.25,
    fill = Color("orange3")
)

arch
track
sweep
<Animation>
    <Animation flow="sequence">
        {ribbon.create(duration = 1s)}
        {wait(400ms)}
        {ribbon.uncreate(duration = 1s)}
    </Animation>
    <Animation flow="sequence">
        {arch.scale_to(1.12, duration = 1.2s, ease = "smootherstep")}
        {arch.scale_to(1, duration = 1.2s, ease = "smootherstep")}
    </Animation>
    {animate(turn, to = 1, duration = 2.4s, ease = "linear")}
</Animation>
```

- 开放路径默认使用 `1pt` 描边（`width=1pt`）。闭合路径（`closed=true`）会将终点连回 `start` 并填充内部，除非显式设置了描边宽度 `width`。
- `cap` 支持 `"butt"`（默认）、`"round"` 或 `"square"`；`join` 支持 `"round"`（默认）、`"bevel"` 或 `"miter"`。
- 对于任意带描边的 `Path`，`progress`（`0..1`，默认 `1`）按路径长度比例定位前端端点，`span`（`0..1`，默认 `1`）限制其后方可见轨迹的长度。
- 可使用[颜色或线性渐变](../graphics.md)为路径设置样式，并使用 `create()`、`write()` 和 `transform_to(...)` 等[动画方法](../animation.md#animation-methods)制作动画。如需通过二维映射函数扭曲坐标网格和折线，请参阅[可变形网格与路径](../charts/functions-and-data.md#deformable-grids-and-paths)。

## 运动轨迹

`TracedPath(marker, window=850ms)` 会绘制一条可随机跳转定位的轨迹，跟随 `marker.position` 最近 `window` 时长内的运动（默认 `1s`）。将 `marker` 挂载在轨迹之后，即可使其绘制在最上方：

```ebi-scene
../scenes/traced_path.ebi
```

- 将标记居中对齐（`x_align={Align.Center}`、`y_align={Align.Center}`），为 `position` 使用点坐标，并将两个元素都放在顶层或同一个固定尺寸的 `Box` 中且为标记添加 `absolute`（两者都不要放入实时 `sig` 列表中）。
- 增大 `samples`（默认 `64`）以平滑更急的弯道，并使用 `width`、`fill`、`opacity`、`cap` 和 `join` 设置描边样式。

## 图标

使用 `Icon` 渲染 Ebi 内置图标目录中的可缩放矢量图形，可通过 `fill` 或[渐变工具](../graphics.md#linear-gradients)着色：

```ebi-demo-open
mut folder_size = 56pt

let folder = <Icon
    name="document-open-symbolic"
    set="adw"
    width={folder_size}
    fill="blue2"
    position={[-135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let mail = <Icon
    name="mail"
    set="fluent"
    variant="filled"
    w-56
    fill="light1"
    position={[0pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let star = <Icon
    name="star"
    set="material"
    variant="rounded"
    w-60
    bg-linear-to-br
    from-yellow1
    to-orange3
    position={[135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>

folder
mail
star

<Animation>
    <Animation flow="sequence">
        <Animation>
            {folder.shift([0pt, -28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(-14deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 84pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
        {wait(200ms)}
        <Animation>
            {folder.shift([0pt, 28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(0deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 56pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
    </Animation>
    <Animation flow="sequence" padding_start={250ms}>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 450ms, ease = "smootherstep")}
            {mail.scale_to(0.85, duration = 450ms, ease = "smootherstep")}
        </Animation>
        <Animation>
            {mail.shift([0pt, -48pt], duration = 650ms, ease = "spring")}
            {mail.scale_to(1.32, duration = 650ms, ease = "spring")}
            {mail.fill_to(Color("green2"), duration = 650ms)}
        </Animation>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 550ms, ease = "smootherstep")}
            {mail.scale_to(1, duration = 550ms, ease = "smootherstep")}
            {mail.fill_to(Color("light1"), duration = 550ms)}
        </Animation>
    </Animation>
    <Animation padding_start={450ms}>
        <Animation flow="sequence">
            <Animation>
                {star.shift([0pt, -26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1.4, duration = 750ms, ease = "smootherstep")}
            </Animation>
            <Animation>
                {star.shift([0pt, 26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1, duration = 750ms, ease = "smootherstep")}
            </Animation>
        </Animation>
        {star.rotate_to(360deg, duration = 1.5s, ease = "smootherstep")}
    </Animation>
</Animation>
```

| `set` | 目录 | `variant` |
| --- | --- | --- |
| `"adw"`（默认） | Adwaita 与 GNOME Icon Development Kit | `"symbolic"`（`name` 上的 `-symbolic` 后缀可选） |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"`（默认）、`"filled"`、`"light"` |
| `"material"` | Google Material Symbols | `"outlined"`（默认）、`"rounded"`、`"sharp"`、`"outlined-filled"`、`"rounded-filled"`、`"sharp-filled"` |

仅设置一个尺寸（`width` 或 `height`）可按比例缩放，同时设置两个尺寸则会在保持纵横比的前提下将图标居中显示在该框内。你也可以调用 `Icon("search", set="material", width=24pt, fill=Color("blue2"))`。
