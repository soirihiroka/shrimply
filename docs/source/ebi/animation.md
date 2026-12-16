# Animation

Ebi lays out animations in time the way a [Box](elements/box.md) lays out elements in space. An `Animation` schedules its children. Its `gap`, `padding`, and `margin` take durations such as `250ms`, while the shapes still use points or percentages for their positions.

```ebi-demo-open
fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} font_weight={650} fill="light1" position={[x, 37%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let rise = [0%, -44%]
let fall = [0%, 44%]

fn bob(item: Element, leg: Duration): Animation {
    return <Animation flow="sequence">
        {item.shift(rise, duration=leg, ease="smootherstep")}
        {item.shift(fall, duration=leg, ease="smootherstep")}
    </Animation>
}

fn square(x: Percent, color: Color): Element {
    return <Box w-32 h-32 rounded-6 fill={color} position={[x, 16%]}
        x_align={Align.Center} y_align={Align.Center} />
}

let blue = square(-33%, Color("blue3"))
let violet = square(-11%, Color("purple3"))
let orange = square(11%, Color("orange2"))
let green = square(33%, Color("green3"))

<Animation>
    {caption(-33%, "Parallel")}
    {caption(-11%, "Sequence")}
    {caption(11%, "Offset")}
    {caption(33%, "Repeat")}
    {blue}{violet}{orange}{green}
</Animation>

<Animation duration={3s}>
    <Animation flow="parallel">
        {bob(blue, 950ms)}
        {blue.rotate_to(180deg, duration=1.9s, ease="linear")}
    </Animation>
    <Animation flow="sequence" padding={150ms} gap={180ms}>
        {violet.shift(rise, duration=650ms, ease="smootherstep")}
        <Animation margin_start={150ms}>
            {violet.rotate_to(180deg, duration=650ms, ease="linear")}
        </Animation>
        {violet.shift(fall, duration=650ms, ease="smootherstep")}
    </Animation>
    <Animation position_mode="absolute" offset={750ms}>
        {bob(orange, 650ms)}
    </Animation>
    {bob(green, 350ms).repeat(4)}
</Animation>
```

The blue and purple squares have separate movement and rotation actions. The blue square bobs and rotates at the same time. The purple square rises, pauses for the gap plus the turn’s leading margin, turns in place, then comes back down. The orange square starts at `750ms`, and the green square runs four short cycles. Try changing the purple square’s `gap` to `0ms` or the orange square’s `offset` to `1s`.

## Flow and spacing

| Control | Effect on the timeline |
| --- | --- |
| `flow="parallel"` | Children run together by default. Each has its own duration. An auto-sized group takes the longest in-flow span plus its own padding. |
| `flow="sequence"` | Children play in order. Top-level animation statements also play in order. |
| `gap` | Inserts time between adjacent children in a sequence. |
| `stagger={150ms}` | In parallel flow, adds 150ms to each successive child’s start delay. Absolute children keep their own timing and do not count toward the delay. |
| `padding`, `padding_start`, `padding_end` | Reserve time at the start and end of a group. `padding` sets both sides, and the side-specific attributes can override it. |
| `margin`, `margin_start`, `margin_end` | Reserve time around a child in its parent’s flow. `margin` sets both sides. |
| `wait(500ms)` | Adds an explicit pause as a child or top-level statement. |
| `wait_until("reveal", at=2s)` | Holds the current scene until two seconds from the start of the Ebi source. |

Nest the two flows to build independent sequences inside one parallel group. In the demo, the blue square’s upward and downward moves form one sequence while its rotation runs alongside it.

**Sync with narration**

Use `wait_until` directly in the entry script, once per unique literal name. A cue must come at or after the preceding animation ends. The next action starts at the cue, so editing an earlier pause leaves later cues at their specified times.

```ebi-scene
scenes/cues.ebi
```

In Shrimply, drag a name along the bottom of the Ebi clip to change its time for that clip. The marker snaps to a project frame and stays within the available pauses. Release to save one edit, or undo to restore its old time. Clip trim handles take precedence at the edges. Labels appear on the original pass at the top level. You can also edit the time in the inspector, including when labels are too close together to show. The CLI accepts a duration override such as `--set cue.reveal='"3/2s"'`.

## Align work in a fixed duration

Set a group’s `duration` to give it a time window. Use `justify` to distribute spare time inside that window, after padding, gaps, and margins. Each square below has the same rise, return, and three-second window.

```ebi-demo-open
type Alignment = "start" | "center" | "end" | "between" | "around" | "evenly"

fn compare(x: Percent, mode: Alignment): Animation {
    let tile = <Box w-22 h-22 rounded-5 bg-blue3 position={[x, 20%]}
        x_align={Align.Center} y_align={Align.Center} />
    return <Animation>
        <Text font_size={10pt} fill="light1" position={[x, 39%]}
            x_align={Align.Center} y_align={Align.Center}>{mode}</Text>
        {tile}
        <Animation flow="sequence" duration={3s} justify={mode}>
            {tile.shift([0%, -50%], duration=550ms, ease="smootherstep")}
            {tile.shift([0%, 50%], duration=550ms, ease="smootherstep")}
        </Animation>
    </Animation>
}

<Animation>
    {compare(-40%, "start")}
    {compare(-24%, "center")}
    {compare(-8%, "end")}
    {compare(8%, "between")}
    {compare(24%, "around")}
    {compare(40%, "evenly")}
</Animation>
```

- `start`, `center`, and `end` place the sequence as a block. In parallel flow, `center` and `end` align each child against the window individually.
- `between` puts all spare time between the moves, so that square spends the longest at the top.
- `around` gives the outside edges half as much spare time as the space between the moves. `evenly` gives each space the same share.

## Size, offset, and clip a group

| Control | Effect on the timeline |
| --- | --- |
| `duration="auto"` | The default. Measures the group's in-flow children. |
| `duration="match_parent"` | Uses the constrained parent’s content duration after padding and the child’s margins. Give the parent a fixed duration or a duration resolved from its own parent. |
| `offset` | Shifts a child earlier or later from its scheduled start. A relative child keeps its original slot in the sequence. |
| `position_mode="absolute"` | Places a child from the parent’s content start, plus its offset and leading margin. It takes up zero time in the parent’s flow. |
| `overflow="hidden"` | The default. Clips child actions to the group’s window. A clipped move holds the value it reached at the boundary. |
| `overflow="visible"` | Lets children keep running beyond the group’s window, within any enclosing time limits. |

The blue square takes the full padded window to go up and down. The purple square’s rise starts `250ms` early in its sequence, and its return keeps its original start. The orange square freezes halfway down when its group ends. The green square completes the same move because its group allows overflow.

```ebi-demo-open
fn marker(x: Percent, color: Color): Element {
    return <Box w-30 h-30 rounded-6 fill={color} position={[x, 18%]}
        x_align={Align.Center} y_align={Align.Center} />
}

fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} fill="light1" position={[x, 39%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let blue = marker(-33%, Color("blue3"))
let purple = marker(-11%, Color("purple3"))
let orange = marker(11%, Color("orange2"))
let green = marker(33%, Color("green3"))
let rise = [0%, -46%]
let fall = [0%, 46%]

fn round_trip(item: Element, clipping: "hidden" | "visible"): Animation {
    return <Animation flow="sequence" duration={1.5s} overflow={clipping}>
        {item.shift(rise, duration=1s, ease="linear")}
        {item.shift(fall, duration=1s, ease="linear")}
    </Animation>
}

<Animation>
    {caption(-33%, "Fill time")}
    {caption(-11%, "Start early")}
    {caption(11%, "Clip")}
    {caption(33%, "Overflow")}
    {blue}{purple}{orange}{green}
</Animation>

<Animation duration={3s} padding={250ms}>
    <Animation duration="match_parent" target={blue}>
        <MoveTo to={Curve(points=[[-33%, 18%], [-33%, -28%], [-33%, 18%]])}
            duration="match_parent" ease="linear" />
    </Animation>
    <Animation flow="sequence" padding_start={250ms} gap={150ms}>
        <Animation offset={-250ms}>
            {purple.shift(rise, duration=750ms, ease="linear")}
        </Animation>
        {purple.shift(fall, duration=750ms, ease="linear")}
    </Animation>
    {round_trip(orange, "hidden")}
    {round_trip(green, "visible")}
</Animation>
```

## Reuse and repeat a plan

Assign an `Animation` to a variable or return it from a function, then place it where you want it to play. The demo’s `bob` returns a sequence. `bob(green, 350ms).repeat(4)` plays it four times alongside the other objects. Use `.repeat(forever)` for a positive, finite cycle that keeps running. A fixed enclosing window can clip an indefinite loop. Use `wait(forever)` to hold the current frame indefinitely.

## Animation methods

Call these methods on an element or a list of elements. An action shows its target when it starts. Show a visual earlier by placing its name or XML directly in the script or as a child of an `Animation`. Set `duration` and `ease` as needed. The default duration is `300ms`. Motion defaults to `"spring"`, and fade, fill, and reveal default to `"smootherstep"`.

| Method | Effect |
| --- | --- |
| `move_to([x, y])`, `shift([dx, dy])` | Set a position or add an offset. Use lengths or percentages. |
| `rotate_to(angle)`, `scale_to(number)` | Rotate or scale. A `Box` rotates around the center of its resolved layout rectangle. |
| `transform_to(to)` | Morph a shape into a target shape while keeping the receiver's identity. |
| `transform_from_copy(from)` | Animate the receiver from a copy of the source, leaving the source in place. |
| `fill_to(color)` | Change the fill. |
| `fade_in()`, `fade_out()` | Animate opacity. |
| `create()`, `uncreate()` | Draw or erase a vector outline. |
| `write()`, `unwrite()` | Trace and fill or erase an outline. |
| `grow_from_center()`, `shrink_to_center()` | Scale a fixed-size, centered, unrotated element. |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | Reveal or scale horizontally from an origin. |
| `ripple()` | Play a [press ripple](elements/box.md#ripple-effects) on a Box. The default duration is `825ms`. |

Use `animate(input, to=value, duration=1s)` to change a [mutable variable](variables.md). Pass `curve=` to animate through [keyframes](types/curves.md).

**Transform shapes**

```ebi-scene
scenes/transform.ebi
```

The blue tile becomes an orange disk. The disk is a template, so the visible
element is still `tile`. Then `peak` starts at the tile's current shape and
position and becomes a green triangle. Finally, the disk and triangle swap places
while keeping their shapes.

Pass equally sized lists to transform several shapes together. Pairing follows
list order. With `match_shapes=true`, identical local geometry pairs first,
ignoring position, rotation, scale and color. Remaining shapes pair in order.

Use static `Path` elements or empty `Box` elements with fixed lengths and solid
fills. Pair open strokes with open strokes, closed strokes with closed strokes,
and filled shapes with filled shapes. Use the same parent coordinates, alignment,
stroke style, border, effects, stretch and reveal for each pair. For a centered
path, set both Box alignments to `Align.Center`. Leave padding, clipping and
materials on a containing Box. The transform controls shape, position, rotation,
scale, fill and opacity together.

## Visual checks

Use `assert(inside_canvas(card), at=1s)` to catch an offscreen element. Other relations include `above`, `below`, `left_of`, `right_of`, `contains`, `overlaps`, `disjoint`, and `touches`. For example, `always(one.above(two))` tests the whole animation.
