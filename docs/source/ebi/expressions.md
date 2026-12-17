# Property Expressions

Use the code button beside an inspector property to drive it with
[Ebi](syntax.md). The expression receives the property's normal or keyframed
`value` and evaluates at the current clip time; the final expression produces
the new value.

```ebi
value + sin(t)
```

For inline AI completions while editing expressions on desktop, see the
[GitHub Copilot integration](../editor/integrations/copilot.md).

## Writing expressions

Use `return` when a script branches. Parentheses around conditions are optional:

```ebi
if t < 1s {
    return value
} else if t < 2s {
    return value * 2
}
value * 3
```

Use `condition ? yes : no` to choose a value; only the selected branch runs:

```ebi
t < 1 ? 0 : 100
```

Property expressions support math, lists, typed functions, local variables,
and [shared values](variables.md#sharing-values-between-clips). Scene
construction, animation scheduling, resource reads and imports require an
[Ebi scene](elements.md).

For example, put this expression on **Position**. In **Signals**, set
**Gain** to the desired distance and choose a numeric export such as
`wave` for **Level source**. With the local defaults the clip moves 25 pixels
to the right. Other expressions and scenes can use `offset` as a source.

```ebi
sig level = reflect(0.25)
let gain = reflect(100)
export sig offset = level * gain
value + [offset, 0]
```

To share a keyframed numeric property without changing it, put
`export sig amount = value` on the first line and `value` on the last line.

## Property values

* Numbers expose `value` and `x`.
* 2D and 3D vectors expose `value` as a fixed-size numeric list and provide
  `x`, `y`, and (for 3D) `z`. Return a list of the same size.
* Colors expose a `Color` and channels `r`, `g`, `b`, and `a` in `0..1`. Return
  an Ebi color such as `Rgb(r, g, b, alpha=0.5)` or `Hsv(120deg, 0.8, 1)`.
* Booleans and text return `Bool` and `String`. For a discrete choice, return
  its option key as a string.

Add a vector directly to an animated position:

```ebi
value + [0, sin(t * 4) * 20]
```

## Project values and time

* `t` is the clip's expression time (`time` and `local_t` are aliases). These
  values and `duration` use Ebi's exact `Duration` type, which converts to
  seconds when used as a `Number`.
* `fps` is the effective frame rate using the exact `Rate` type; multiplying a
  duration by `fps` gives a frame count.
* `canvas_width` and `canvas_height` give the project canvas dimensions.
  `media_width` and `media_height` (`source_width` / `source_height` aliases)
  give the source dimensions or fall back to the canvas.
* `seed` is a deterministic integer for the current item and time.

`frame_index(t, fps)` returns the containing frame index.
`timecode(frame, fps, drop_frame=false)` formats a nonnegative frame as SMPTE
timecode, and `timecode_parts` returns `{hours, minutes, seconds, frames}`:

```ebi
timecode(frame_index(t, fps), fps, drop_frame=true)
```

## Math and audio

`sin`, `cos`, and `tan` take radians or an angle such as `45deg`.
`lerp(a, b, progress)` interpolates numbers or matching numeric lists. `trunc`
discards the fractional part of a number.

`random()` returns a deterministic sample in `[-1, 1)`. `shake()` produces
smooth noise at the current time. Pass a dimensionless phase to control its rate
and distinct seeds for independent axes:

```ebi
let phase = t * 8
value + [shake(phase, 0), shake(phase, 1)] * 12
```

`vol()` returns the current peak amplitude of the full audio mix in `0..1`.
`vol([0, 2])` selects zero-based audio tracks. `mouth()` and `mouth([0, 2])`
follow the same track selection rules; see [Lip Sync](lip-sync.md).

## Errors

When an expression is empty, disabled, fails, or returns the wrong type,
Shrimply falls back to the property's normal or keyframed value.
