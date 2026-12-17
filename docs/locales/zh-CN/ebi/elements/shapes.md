# 形状与图标

## 矢量路径

使用 `Path` 绘制折线、圆弧和闭合矢量图形。每个分段都从上一分段的终点开始：`{to = [x, y]}` 绘制直线，`{center = [cx, cy], sweep = angle}` 围绕 `center` 扫出一段圆弧（正角度为顺时针方向；`360deg` 绘制完整圆形）。

```ebi-demo-open
mut head = 0.25

Path(start=[-110pt, -24pt], segments=[
    {to=[-58pt, -24pt]},
    {center=[-58pt, 0pt], sweep=90deg},
    {to=[-34pt, 32pt]},
], width=6pt, cap="round", fill=Color("blue2"))

Path(position=[18pt, 0pt], start=[26pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, fill=Color("purple3"))

Path(position=[102pt, 0pt], start=[28pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, width=5pt, cap="round", progress=head, span=0.35, fill=Color("orange3"))

animate(head, to=1, duration=1.8s, ease="linear")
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
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | 目录 | `variant` |
| --- | --- | --- |
| `"adw"`（默认） | Adwaita 与 GNOME Icon Development Kit | `"symbolic"`（`name` 上的 `-symbolic` 后缀可选） |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"`（默认）、`"filled"`、`"light"` |
| `"material"` | Google Material Symbols | `"outlined"`（默认）、`"rounded"`、`"sharp"`、`"outlined-filled"`、`"rounded-filled"`、`"sharp-filled"` |

仅设置一个尺寸（`width` 或 `height`）可按比例缩放，同时设置两个尺寸则会在保持纵横比的前提下将图标居中显示在该框内。你也可以调用 `Icon("search", set="material", width=24pt, fill=Color("blue2"))`。
