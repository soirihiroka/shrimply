# Variables

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```

Change the target level to see the circle zoom, the rectangle turn, and the
progress meter update together.

## Bindings and reactivity

Ebi has three binding forms:

- `let` captures an immutable snapshot of a value as it is now.
- `mut` creates a mutable input you can reassign or drive with `animate(...)`.
- `sig` defines a reactive signal derived from other inputs that updates
  automatically whenever those inputs change.

Standard names are protected, and shadowing an enclosing binding is an error.

Element attributes keep live expressions. Use `let saved = level` when you need
a snapshot instead of a live dependency. Signal expressions must be pure, and
two animations cannot write to the same `mut` input at the same time.

For passing and returning live signals in functions, see
[Signal parameters and returns](functions.md#signal-parameters-and-returns).
For keyframed signal animation, see [Curves](types/curves.md).

## Reflected inputs

`reflect(default, key=..., label=...)` exposes a typed runtime input at module
scope so values can be adjusted in Shrimply's inspector, the browser
playground, or the [CLI](cli.md#reflected-input-overrides):

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```

Change the title, accent color, or opacity above to see the record update.
**Reset** restores the defaults.

### Bounded numeric and unit types

`Percent<0%, 100%, 5%>` declares an inclusive minimum, inclusive maximum, and
inspector control step in that order. All three arguments use the base type's
unit—for example, `Number<0.25, 3, 0.05>` for playback speed or
`Duration<0s, 2s, 50ms>` for a delay. An explicit value such as `53%` is still
valid inside the bounds, and Ebi checks bounds on both defaults and overrides.

Name any of the arguments to set them independently. For example,
`Length<step=1pt>` keeps the length unbounded and gives its inspector
control a 1 pt increment. `Length<12pt, step=1pt>` also sets a minimum.
Omitted bounds and increments use the base type's settings.

### Reflection rules

- Default keys are `relative/file.ebi::variable_name` (plus nested field paths
  such as `style.fill`). Set an explicit `key="..."` to keep saved overrides
  stable across variable renames; duplicate keys fail.
- `reflect` must execute once at module scope, outside helpers, loops and
  branches. In a `sig` declaration it must be the entire initializer. Put
  calculations in a separate signal.

### Sharing values between clips

In Shrimply, `let gain = reflect(100)` gives the clip an editable constant.
Use `sig level = reflect(0.25)` when the input should also accept a connection.
The default supplies the local value until you override it or connect a source.

Prefix a top-level `let` or `sig` with `export` to offer its value to other
clips. For example, this scene exports a changing number and an editable color.

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

In the receiving clip’s **Signals** inspector, select a compatible export
from the input’s **source** menu. The menu lists scenes and
[property expressions](expressions.md) in the same sequence and excludes
connections that would create a cycle. Shrimply samples the source at the
current sequence time using the source clip’s own clock. Choose **Local** to
disconnect and recover your local value. A missing export appears as
**Unavailable** until you disconnect or choose a replacement.
