# Shapes and Icons

## Vector paths

Use `Path` to draw polylines, circular arcs, and closed vector shapes. Each
segment starts where the previous segment ended: `{to = [x, y]}` draws a
straight line, and `{center = [cx, cy], sweep = angle}` sweeps an arc around
`center` (positive angles sweep clockwise; `360deg` draws a full circle).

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

- Open paths default to a `1pt` stroke (`width=1pt`).
  Closed paths (`closed=true`) connect the final point back to `start` and fill
  their interior unless you set an explicit stroke `width`.
- `cap` accepts `"butt"` (default), `"round"`, or `"square"`;
  `join` accepts `"round"` (default), `"bevel"`, or `"miter"`.
- On any stroked `Path`, `progress` (`0..1`, default
  `1`) positions the leading tip as a fraction of path length and `span`
  (`0..1`, default `1`) limits the visible trail behind it.
- Style paths with [colors or linear gradients](../graphics.md) and animate them
  with [animation methods](../animation.md#animation-methods) such as `create()`,
  `write()`, and `transform_to(...)`. To warp coordinate grids and polylines by
  a 2D mapping function, see
  [Deformable grids and paths](../charts/functions-and-data.md#deformable-grids-and-paths).

## Motion trails

`TracedPath(marker, window=850ms)` draws a seekable trail following the last
`window` of `marker.position` (default `1s`). Mount `marker` after the trace to
draw it on top:

```ebi-scene
../scenes/traced_path.ebi
```

- Center the marker (`x_align={Align.Center}`, `y_align={Align.Center}`), use
  point coordinates for `position`, and place both elements at the top level or
  inside one fixed-size `Box` with `absolute` on the marker (keep both outside
  live `sig` lists).
- Increase `samples` (default `64`) for tighter bends, and style the stroke with `width`, `fill`, `opacity`, `cap`, and `join`.

## Icons

Use `Icon` to render scalable vector artwork from Ebi's bundled icon catalogs,
colored with `fill` or [gradient utilities](../graphics.md#linear-gradients):

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Catalog | `variant` |
| --- | --- | --- |
| `"adw"` (default) | Adwaita and GNOME Icon Development Kit | `"symbolic"` (optional `-symbolic` suffix on `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (default), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (default), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Set one dimension (`width` or `height`) to scale proportionally, or both to
center the icon inside that box while preserving aspect ratio. You can also call
`Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
