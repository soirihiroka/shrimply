# Layout

`Box` is Ebi's general-purpose layout container and rounded rectangle. It
arranges children with flexbox flow, clips and scrolls overflowing content, and
shares typography, overflow, and sizing utilities with
[Text and Fonts](layout/text.md), [Code](code.md), and [Math (TeX)](layout/tex.md).

For surface finishes (`Material.*`) and GPU pixel `Effect`s on boxes, see
[Materials and Effects](graphics/materials-and-effects.md). To lay out actions
in time using the same flow model, see [Animation](animation.md).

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


## Arrange children

A plain `Box` is transparent, fills the available width, and stacks its children
vertically. Adding `flex-row` (or `flex`) switches to horizontal flex flow, and
`flex-col` switches to vertical flex flow. A flex container without an explicit
width shrinks to fit its contents; add `w-full` when it should span the parent.

| Utility or attribute | Effect |
| --- | --- |
| `flex-row` (`flex`), `flex-col` | Horizontal or vertical flex direction (`flex_direction`). |
| `gap-8`, `p-16` | Space between children (`gap`) or inside the box (`padding`). |
| `items-start`, `items-center`, `items-end` | Cross-axis alignment (`align={Align.Center}`). |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Main-axis distribution (`justify={Justify.SpaceBetween}`). |
| `grow`, `grow-0`, `shrink`, `shrink-0`, `basis-80`, `flex-1`, `flex-none` | Main-axis growth, shrinkage, and starting size (`flex_grow`, `flex_shrink`, `flex_basis`). |
| `flex-wrap` | Wrap children onto additional lines when space runs out (`wrap=true`). |

## Size, align, and position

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

- `w-240` and `h-100` set sizes in points. `w-full` and `h-full`
  expand to `100%` of the parent's content box (or the canvas at top level); add
  `shrink-0` in a flex row to prevent shrinking. Percentage utilities such as
  `w-28%` also work directly on tags.
- `x_align={Align.Center}` and
  `y_align={Align.End}` anchor an element within its slot, and
  `position={[x, y]}` shifts it by lengths or percentages.
- `absolute` (`position_mode="absolute"`) overlays an
  element without reserving space in the parent's flow (`relative` is the
  default).
- Call `bg(Color("dark5"))` (including with a reactive
  `sig` color) to set the scene's backdrop color; use `bg(Color("transparent"))`
  for transparent compositing over lower tracks in Shrimply.

## Style utilities

XML tags accept concise utility attributes that lower directly to typed element
parameters. Explicit `name={value}` attributes always override utility defaults.

| Category | Utilities | Expands to |
| --- | --- | --- |
| Surface presets | `card`, `raised`, `pill`, `suggested`, `destructive` | Preconfigured `radius`, `fill`, and `padding` (`card` = 12pt radius/padding on `card_bg_dark`; `pill` = full radius + 8pt padding). |
| Corner radius | `rounded-none`, `rounded-sm` (4pt), `rounded` (8pt), `rounded-lg` (12pt), `rounded-xl` (18pt), `rounded-full`, `rounded-N` | `radius` in points (or `"full"`). Combine with `corner_style="continuous"` on `Box` for squircle corners. |
| Fill and gradients | `bg-COLOR`, `bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | Solid `fill` or `LinearGradient`; see [Colors and Gradients](graphics.md#linear-gradients). |
| Borders | `border` (1pt), `border-N`, `border-COLOR` | `border_width` in points and `border_color`. |
| Sizing and spacing | `w-N`, `w-N%`, `w-full`, `h-N`, `h-N%`, `h-full`, `basis-N`, `p-N`, `gap-N` | `width`, `height`, `flex_basis`, `padding`, and `gap`. |
| Typography | `text-sm` (12pt), `text-base` (16pt), `text-lg` (20pt), `text-xl` (24pt), `title` (32pt), `text-COLOR` | `font_size` and text `fill`; see [Text and Fonts](layout/text.md). |
| Wrapping and overflow | `whitespace-*`, `wrap-*`, `overflow-*`, `overflow-x-*`, `overflow-y-*` | Text wrapping and scroll clipping rules. |

## Overflow and scrolling

Set `overflow` (or `overflow_x` and `overflow_y`) on a `Box` to clip children
and animate scroll offsets:

- `"auto"`: show a scrollbar when content overflows
- `"scroll"`: always show a scrollbar
- `"hidden"`: clip content and scroll programmatically without a scrollbar
- `"visible"`: allow children to extend past the box (both axes must be `"visible"`)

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

Pass `to` for both axes, `x` or `y` for a single axis, or `line` / `range` on a
[Code](code.md) block (1-based line numbers). Bind `scroll={offset}` on several
views and animate `offset` with `animate(...)` to scroll them in lockstep.

## Attachments and layout queries

Use `Attach` to keep a callout, badge, or label anchored to another element as
it moves, resizes, or rotates:

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])`
places the bottom-center of `badge` 6 points above the top-center of `card`
using its axis-aligned bounds after layout and rotation (excluding overflowing
children) and mounts both elements. Leave `child.position` at zero and animate
`offset` for relative motion. For a live demo combining `Attach` with a panning
2D camera, see [2D and 3D Scenes](elements/scenes.md#2d-scenes-and-cameras).

To inspect static initial layout geometry before mounting (excluding animation
tracks):

| Function | Returns |
| --- | --- |
| `element_bounds(item, within=group)` | `{min, max}` points relative to the canvas center. |
| `element_anchor(item, at=[50%, 50%], within=group)` | Point at a percentage anchor on `item`'s bounds. |
| `local_to_world(item, point, within=group)` | Maps from `item`'s local coordinates (top-left origin on `Box`) to canvas coordinates. |
| `world_to_local(item, point, within=group)` | Inverse mapping from canvas coordinates to `item`'s local coordinates. |

Omitting `within` lays `item` out in isolation.
