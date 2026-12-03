# Animation

```ebi-demo-open
let marker = <Box w-58 h-58 rounded-full bg-blue3 position={[-95pt,0pt]} x_align={Align.Center} y_align={Align.Center}/>
let tile = <Box w-58 h-58 rounded-lg bg-purple3 position={[95pt,0pt]} x_align={Align.Center} y_align={Align.Center}/>
<Animation>
    {marker.shift([0pt,-48pt], duration=900ms, ease="smootherstep")}
    {tile.rotate_to(180deg, duration=900ms, ease="smootherstep")}
</Animation>
<Animation>
    {marker.shift([0pt,48pt], duration=900ms, ease="smootherstep")}
    {tile.rotate_to(360deg, duration=900ms, ease="smootherstep")}
</Animation>
```

The dot and tile move together inside each `Animation`. Change the first opening tag that contains motion to `<Animation flow="sequence">` to see those actions run one after the other.

## Build elements

Use XML to create and group visual elements. An element method such as `title.scale_to(...)` shows its target when the action begins. To show an element directly, put its name or XML on its own line in the script. This also works for elements whose attributes follow signals. See [Layout](layout.md) for sizes, alignment, and child placement.

## Animate in order

Top-level animation statements play in order. Assign an animation to a variable or return it from a function when you want to play it later. Use `wait(500ms)` to hold the current frame.

## Run together

An `Animation` runs its children together by default. Include a visual child to show it immediately. Set `flow="sequence"` to play children in order.

## Animation methods

Call these methods on an element or a list of elements. Set `duration` and `ease` as needed. The default duration is `300ms`. Motion defaults to `"spring"`, and fade, fill, and reveal default to `"smootherstep"`.

| Method | Effect |
| --- | --- |
| `move_to([x, y])`, `shift([dx, dy])` | Set a position or add an offset. Use lengths or percentages. |
| `rotate_to(angle)`, `scale_to(number)` | Rotate or scale. A `Box` rotates around the center of its resolved layout rectangle. |
| `fill_to(color)` | Change the fill. |
| `fade_in()`, `fade_out()` | Animate opacity. |
| `create()`, `uncreate()` | Draw or erase a vector outline. |
| `write()`, `unwrite()` | Trace and fill or erase an outline. |
| `grow_from_center()`, `shrink_to_center()` | Scale a fixed-size, centered, unrotated element. |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | Reveal or scale horizontally from an origin. |

Use `animate(input, to=value, duration=1s)` to change a [signal input](signals.md). Pass `curve=` to animate through [keyframes](curves.md). Use `animation.repeat(count)` or `animation.repeat(forever)` to repeat a positive, finite cycle. `wait(forever)` holds the result.

## Layout and timing options

Set `duration` on `Animation` to control its time span. Use `"auto"` to measure children or `"match_parent"` to fill the parent. In a sequence, use `gap` or `padding` with durations. A child with `position_mode="absolute"` is excluded from the group's measured duration.

## Visual checks

Use `assert(inside_canvas(card), at=1s)` to catch an offscreen element. Other relations include `above`, `below`, `left_of`, `right_of`, `contains`, `overlaps`, `disjoint`, and `touches`. For example, `always(one.above(two))` tests the whole animation.
