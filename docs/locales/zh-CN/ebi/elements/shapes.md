# 形状与图标

使用 `Path` 绘制直线、圆弧、圆以及闭合形状。每一段都从前一段的终点开始。直线使用 `to` 指定终点。圆弧使用 `center` 和 `sweep` 指定圆心与扫掠角度，当前点到圆心的距离即为半径。正角度表示顺时针扫掠，负角度表示逆时针扫掠，360 度则构成一个完整的圆。

```ebi-demo-open
Path(start = [-52pt, -24pt], segments = [
    {to = [0pt, -24pt]},
    {center = [0pt, 0pt], sweep = 90deg},
    {to = [24pt, 32pt]},
], width = 6pt, cap = "round", fill = Color("blue2"))

Path(position = [95pt, 0pt], start = [24pt, 0pt],
    segments = [{center = [0pt, 0pt], sweep = 360deg}],
    closed = true, fill = Color("purple3"))
```

开放路径默认使用 1pt 描边，设置 `width` 可修改描边宽度。闭合路径会连接首尾两点并填充内部区域，除非你显式设置了描边宽度。`cap` 接受 `"butt"`（默认）、`"round"` 或 `"square"`。`join` 接受 `"round"`（默认）、`"bevel"` 或 `"miter"`。

使用[颜色与渐变](../types/colors.md)设置填充效果，使用[动画方法](../animation.md#animation-methods)移动或显现路径。对于同时需要布局或圆角的矩形元素，请使用 `Box`。

## 图标

使用 `Icon` 从内置图标集中绘制图标。使用 `fill` 或渐变工具为图形（包括其描边）着色。图标是矢量路径，会随场景缩放。

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | 图标库 | `variant` |
| --- | --- | --- |
| `adw`（默认） | Adwaita 与 GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular`（默认）、`filled`、`light` |
| `material` | Google Material Symbols | `outlined`（默认）、`rounded`、`sharp`、`outlined-filled`、`rounded-filled`、`sharp-filled` |

Adwaita 图标名称支持可选的 `-symbolic` 后缀。Fluent 和 Material 使用诸如 `mail`、`arrow_left` 和 `calendar_month` 等名称。可用性因具体图标和变体而异。该 API 支持基于路径的图形，对于需要嵌入图像或 SVG 效果的图标则会报错。

图标默认采用其原始尺寸。设置 `width` 或 `height` 可按比例缩放。如果同时设置了两者，图形会在边框内居中并保持其纵横比。图标支持常规的元素布局和动画属性，包括不透明度、旋转和缩放。你也可以调用 `Icon("search", set = "material", width = 24pt, fill = Color("blue2"))`。
