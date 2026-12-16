# Shapes and Icons

Use `Path` to draw lines, arcs, circles, and closed shapes. Every segment starts at the preceding endpoint. A line names its endpoint with `to`. An arc names its `center` and `sweep`. The distance from the current point to the center sets the radius. Positive angles sweep clockwise, negative angles sweep counterclockwise, and 360 degrees makes a full circle.

```ebi-demo-open
Path(start = [-52pt, -24pt], segments = [
    {to = [0pt, -24pt]},
    {center = [0pt, 0pt], sweep = 90deg},
    {to = [24pt, 32pt]},
], width = 6pt, cap = "round", fill = Color("blue2"))

Path(position = [95pt, 0pt], start = [24pt, 0pt],
    segments = [{center = [0pt, 0pt], sweep = 360deg}],
    closed = true, fill = Color("purple3"))
```

An open path uses a 1pt stroke by default. Set `width` to change it. A closed path joins its first and last points and fills the enclosed area unless you set a stroke width. `cap` accepts `"butt"` (default), `"round"`, or `"square"`. `join` accepts `"round"` (default), `"bevel"`, or `"miter"`.

Use [colors and gradients](../types/colors.md) for the fill and [animation methods](../animation.md#animation-methods) to move or reveal paths. Use `Box` for rectangular elements that also need layout or rounded corners.

**Bend a grid and trace a moving point**

```ebi-scene
../scenes/deform.ebi
```

The square and grid share a function that maps each `[x, y]` to a new pair
of data coordinates. Set `progress` from `0` to `1` to interpolate between
the original and mapped positions on screen. Ebi reuses the mapped points
when only progress changes. Use `parameter=` to pass a changing third
argument to the mapping function.

- `ax.deform_grid(f)` draws a line at each x and y tick.
- `ax.deform_path(f, points=..., closed=true)` maps a polyline, including
  the closing edge. Omit `closed` for an open path.
- Both use `samples=32` intervals per grid line or polyline edge by default.
  Increase the count for sharper bends. Each element accepts up to 16,384 points.

The orange trace follows the orbit and the pale stroke travels around the
frame. In both cases `progress` sets the head and `span` limits the visible
trail behind it. Both are numbers from `0` to `1` and default to `1`.
On `plot_parametric_curve` and `plot_polar_graph` they measure fractions of
the parameter range. On a stroked `Path` they measure fractions of the path
length. Set `width` on a closed path to trace its outline.

**Follow an animated element**

```ebi-scene
../scenes/traced_path.ebi
```

`TracedPath(marker, window=850ms)` draws the last 850 milliseconds of
`marker.position`. Draw the marker after the trace to keep it on top.
The final `wait` lets the trail shrink away after the marker stops.
Ebi samples the motion at the requested time, so jumping straight to a
frame gives the same trail as playing from the beginning.

Use a centered marker with a position in points. Place both elements at
the top level or in one `Box` with a width and height. In a `Box`, give the marker
the `absolute` utility or set `position_mode="absolute"`. The trace uses
absolute positioning automatically. Keep both elements outside live lists.

The trace starts when both elements appear. It follows position animations,
including curves, and signals that can be evaluated without running a live
plot. It uses shared parent coordinates and ignores changes to the marker's
opacity, rotation and scale.

The window defaults to `1s`. Increase `samples` from the default of 64 for
tighter bends or faster motion. Each trace accepts 2 to 4,096 samples,
with a total of 16,384 across the scene. Historical signal evaluations
share a budget of 65,536 expression nodes per frame. Use the same `width`,
`fill`, `cap` and `join` options as an open path.

## Icons

Use `Icon` to draw from a bundled icon set. Use `fill` or gradient utilities to color the artwork, including its strokes. Icons are vector paths and scale with the scene.

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Artwork | `variant` |
| --- | --- | --- |
| `adw` (default) | Adwaita and the GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular` (default), `filled`, `light` |
| `material` | Google Material Symbols | `outlined` (default), `rounded`, `sharp`, `outlined-filled`, `rounded-filled`, `sharp-filled` |

Adwaita names accept the optional `-symbolic` suffix. Fluent and Material use names such as `mail`, `arrow_left`, and `calendar_month`. Availability varies by icon and variant. The API supports path-based artwork, and reports an error for icons that require embedded images or SVG effects.

An icon defaults to its source size. Set `width` or `height` to size it proportionally. If both are set, the artwork is centered inside the frame and keeps its aspect ratio. Icons accept the usual element layout and animation properties, including opacity, rotation, and scale. You can also call `Icon("search", set = "material", width = 24pt, fill = Color("blue2"))`.
