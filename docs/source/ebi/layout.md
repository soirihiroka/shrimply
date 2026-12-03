# Layout

```ebi-demo-open
mut panel_width = 330pt
let panel = <Box width={panel_width} p-16 gap-8 rounded-xl bg-card_bg_dark
    flex flex-row flex-wrap justify-center items-center x_align={Align.Center} y_align={Align.Center}>
    <Box w-84 h-50 rounded-lg bg-blue4 flex items-center justify-center><Text>One</Text></Box>
    <Box w-84 h-50 rounded-lg bg-purple4 flex items-center justify-center><Text>Two</Text></Box>
    <Box w-84 h-50 rounded-lg bg-green5 flex items-center justify-center><Text>Three</Text></Box>
</Box>
panel
wait(500ms)
animate(panel_width, to=220pt, duration=900ms)
wait(500ms)
animate(panel_width, to=330pt, duration=900ms)
```

As the `Box` narrows, `flex-wrap` moves the third card to the next row. Change the gap, padding, or minimum animated width to try another layout.

Use [Animation](layout-and-animation.md) to lay out when actions play. Its gap and padding use durations.

## Arrange children

A `Box` is transparent by default and stacks its children vertically. A plain `Box` fills the available width and takes its height from its children. Use `flex-row` for horizontal flow or `flex-col` for vertical flex flow. A flex box without a width fits its contents within the available width. Add `w-full` to fill that space.

| Useful attributes | Effect |
| --- | --- |
| `gap-8`, `p-16` | Add space between children or around the contents. |
| `items-start`, `items-center`, `items-end` | Align children across the flow. |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Distribute children along the flow. |
| `grow`, `shrink`, `basis-80` | Control how a child uses available space. |
| `flex-wrap` | Start a new row or column when the children run out of space. |

## Size and place elements

Use `w-240` or `h-100` to set a size in points. Like Tailwind, `w-full` is shorthand for `width={100%}`. It uses the parent's content width after padding, or the canvas width for a top-level element. In a flex row it can shrink to share space with siblings. Use `shrink-0` when the item must keep its full width.

Use `width={60%}` for other percentages or `h-full` to fill a parent's set height. Explicit attributes override utilities.

Use `x_align={Align.Center}` or `y_align={Align.End}` to align the element itself. `position={[x, y]}` offsets it. A child with `absolute` can overlay siblings without taking up space in the flow. For a clipped, scrollable box, see [Scrolling](scrolling.md).
