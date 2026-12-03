# Layout

```ebi-demo-open
bg(Color("#151922"))
mut panel_width = 330pt
let panel = <Box width={panel_width} p-16 gap-8 rounded-xl bg-card_bg_dark
    flex flex-row flex-wrap justify-center items-center x_align={Align.Center} y_align={Align.Center}>
    <Box w-84 h-50 rounded-lg bg-blue4 flex items-center justify-center><Label>One</Label></Box>
    <Box w-84 h-50 rounded-lg bg-purple4 flex items-center justify-center><Label>Two</Label></Box>
    <Box w-84 h-50 rounded-lg bg-green5 flex items-center justify-center><Label>Three</Label></Box>
</Box>
<Animation>{panel}</Animation>
wait(500ms)
animate(panel_width, to=220pt, duration=900ms)
wait(500ms)
animate(panel_width, to=330pt, duration=900ms)
```

As the `Box` narrows, `flex-wrap` moves the third card to the next row. Change the gap, padding, or minimum animated width to try another layout.

## Arrange children

A `Box` is transparent by default, fills the available width, and takes its height from its children. It stacks children vertically. Use `flex flex-row` for a horizontal layout or `flex flex-col` for a vertical flex layout.

| Useful attributes | Effect |
| --- | --- |
| `gap-8`, `p-16` | Add space between children or around the contents. |
| `items-start`, `items-center`, `items-end` | Align children across the flow. |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Distribute children along the flow. |
| `grow`, `shrink`, `basis-80` | Control how a child uses available space. |
| `flex-wrap` | Start a new row or column when the children run out of space. |

## Size and place elements

Use `w-240`, `h-100`, `w-full`, or `h-full` for sizes. Numbers in utilities are points. Use `width={60%}` to size relative to the parent. Explicit attributes override utilities.

Use `x_align={Align.Center}` or `y_align={Align.End}` to align the element itself. `position={[x, y]}` offsets it. A child with `absolute` can overlay siblings without taking up space in the flow. For a clipped, scrollable box, see [Scrolling](scrolling.md).
