# Shapes and Icons

## Vector paths

Use `Path` to draw polylines, circular arcs, and closed vector shapes. Each
segment starts where the previous segment ended: `{to = [x, y]}` draws a
straight line, and `{center = [cx, cy], sweep = angle}` sweeps an arc around
`center` (positive angles sweep clockwise; `360deg` draws a full circle).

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

| `set` | Catalog | `variant` |
| --- | --- | --- |
| `"adw"` (default) | Adwaita and GNOME Icon Development Kit | `"symbolic"` (optional `-symbolic` suffix on `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (default), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (default), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Set one dimension (`width` or `height`) to scale proportionally, or both to
center the icon inside that box while preserving aspect ratio. You can also call
`Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
