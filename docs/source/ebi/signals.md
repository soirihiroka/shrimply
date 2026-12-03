# Signals

```ebi-demo-open
bg(Color("#151922"))
mut level = 0.25
sig bar_width = 252pt * level
let track = <Box w-252 h-10 rounded-full bg-dark3 x_align={Align.Center} position={[0pt, 22pt]}>
    <Box width={bar_width} h-10 rounded-full bg-blue3/>
</Box>
let caption = <Label font_size={36pt} position={[0pt, -24pt]}>{level:.0%}</Label>
<Animation>{track}{caption}</Animation>
animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```

Try changing the target level. The label and the bar both follow the same value.

## Bindings and reactivity

- `let` stores a value as it is now.
- `mut` creates a value you can assign to or animate.
- `sig` derives a value that updates when its inputs change.

Element attributes keep live expressions. Use `let saved = level` when you need a snapshot. Signal expressions must be pure, and two animations cannot write to the same input at the same time.

## Signals in functions

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

A regular parameter receives the current value. Use `sig` on a parameter to keep it live and on the return type to return a live value. A signal parameter also accepts a constant. Write `: sig List<Number>` to return a live list.

Use [reflected inputs](language.md#reflected-inputs) to let people change a value in Shrimply, or [curves](curves.md) to animate a signal through keyframes.
