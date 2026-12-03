# Scrolling

```ebi-demo-open
bg(Color("#151922"))
let viewport = <Box w-284 h-154 p-8 gap-8 rounded-lg bg-card_bg_dark
    overflow="auto" x_align={Align.Center} y_align={Align.Center}>
    <Box w-252 h-66 rounded-lg bg-blue4 flex items-center justify-center><Label>01 · Start</Label></Box>
    <Box w-252 h-66 rounded-lg bg-purple4 flex items-center justify-center><Label>02 · Keep going</Label></Box>
    <Box w-252 h-66 rounded-lg bg-green5 flex items-center justify-center><Label>03 · Almost there</Label></Box>
    <Box w-252 h-66 rounded-lg bg-orange5 flex items-center justify-center><Label>04 · End</Label></Box>
</Box>
<Animation>{viewport}</Animation>
wait(400ms)
viewport.scroll_to(y=100%, duration=1.3s, ease="smootherstep")
wait(400ms)
viewport.scroll_to(y=0%, duration=1.3s, ease="smootherstep")
```

Change the viewport height or scroll to `y=50%`. The percentage is relative to the overflow, so `100%` reaches the end even when you resize the box.

## Scroll API

```ebi-signature
view.scroll_to(
    to?: List<Length, 2> | List<Percent, 2>,
    x?: Length | Percent, y?: Length | Percent,
    line?: Number, range?: CodeRange,
    align: "nearest" | "start" | "center" | "end" = "nearest",
    duration: Duration = 300ms, ease: String = "spring"
): Animation
```

Use `to` for both axes, `x` or `y` for a single axis, or `line` or `range` with [CodeView](code-view.md). Line numbers start at 1. Set `overflow="auto"` to show a scrollbar when needed, `"scroll"` to show it always, `"hidden"` to clip without a scrollbar, or `"visible"` to leave content unclipped. Use `overflow_x` and `overflow_y` to control the axes separately.

## Shared reactive offset

Set `scroll={offset}` on multiple views to keep them together. Animate `offset` with `animate(...)` to move the group.
