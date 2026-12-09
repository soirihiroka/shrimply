# Shapes and Icons

Use `Path` to draw lines, arcs, circles, and closed shapes. Every segment starts at the preceding endpoint. A line names its endpoint with `to`. An arc names its `center` and `sweep`. The distance from the current point to the center sets the radius. Positive angles sweep clockwise, negative angles sweep counterclockwise, and 360 degrees makes a full circle.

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

An open path uses a 1pt stroke by default. Set `width` to change it. A closed path joins its first and last points and fills the enclosed area unless you set a stroke width. `cap` accepts `"butt"` (default), `"round"`, or `"square"`. `join` accepts `"round"` (default), `"bevel"`, or `"miter"`.

Use [colors and gradients](../types/colors.md) for the fill and [animation methods](../animation.md#animation-methods) to move or reveal paths. Use `Box` for rectangular elements that also need layout or rounded corners.

## Icons

Use `Icon` to draw from a bundled icon set. Use `fill` or gradient utilities to color the artwork, including its strokes. Icons are vector paths and scale with the scene.

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Artwork | `variant` |
| --- | --- | --- |
| `adw` (default) | Adwaita and the GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular` (default), `filled`, `light` |
| `material` | Google Material Symbols | `outlined` (default), `rounded`, `sharp`, `outlined-filled`, `rounded-filled`, `sharp-filled` |

Adwaita names accept the optional `-symbolic` suffix. Fluent and Material use names such as `mail`, `arrow_left`, and `calendar_month`. Availability varies by icon and variant. The API supports path-based artwork, and reports an error for icons that require embedded images or SVG effects.

An icon defaults to its source size. Set `width` or `height` to size it proportionally. If both are set, the artwork is centered inside the frame and keeps its aspect ratio. Icons accept the usual element layout and animation properties, including opacity, rotation, and scale. You can also call `Icon("search", set = "material", width = 24pt, fill = Color("blue2"))`.
