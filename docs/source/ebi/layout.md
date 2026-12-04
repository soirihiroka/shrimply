# Layout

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

As the boxes resize, `gap-10` keeps the first row's tiles 10 points apart.
`justify-between` puts the available space between tiles. With
`justify-around`, the outside gaps are half as wide as the gaps between tiles.

In the growth examples, the blue and green tiles keep their main-axis size with
`shrink-0`. The purple and orange tiles start from their `basis-*` sizes and
shrink when space runs out. With room to grow, orange takes twice as much
extra space as purple. This changes widths in the row and heights in the column.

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

```ebi-demo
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

The first tile keeps its 66-point width. The second starts from a 48-point basis and grows into spare space. The third starts at 28% of the row's content width. In the second row, `flex-wrap` moves tiles to new lines as the container narrows.

Use `w-240` or `h-100` to set a size in points. Like Tailwind, `w-full` is shorthand for `width={100%}`. It uses the parent's content width after padding, or the canvas width for a top-level element. In a flex row it can shrink to share space with siblings. Use `shrink-0` when the item must keep its full width.

Use `width={60%}` for other percentages or `h-full` to fill a parent's set height. Explicit attributes override utilities.

Use `x_align={Align.Center}` or `y_align={Align.End}` to align the element itself. `position={[x, y]}` offsets it. A child with `absolute` can overlay siblings without taking up space in the flow. For a clipped, scrollable box, see [Scrolling](scrolling.md).
