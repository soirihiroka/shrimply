# Charts

Start with `Axes()` for a graph or `NumberPlane()` for a grid. The same
coordinates place curves, markers, guides, and labels. Those visuals are
Ebi elements you can place and animate.

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
let amplitude = reflect(1)
fn wave(x: Number, phase: Number): Number {
    return amplitude * sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
animate(phase, to=TAU, duration=3s, ease="linear")
```

Change **Amplitude** to see the curve and marker move together. They derive
their coordinates from the same signal. Moving
the `Plot` moves its axes and all of its children together. Each series can
also be mounted and animated as an independent element. A plot uses the
x-axis range unless you give it a separate `x_range`. For axes, a third range
value is the tick step. In a plot's sampling range it controls the sampling
step. Ebi lengths such as `320pt` set `x_length` and `y_length`.

**Shared axes, categories and dates**

```ebi-scene
../scenes/scales.ebi
```

These two stations share a time axis. The lines reuse one x scale and
one wind speed scale, so a reading at the same instant lines up across
both panels. In the enclosing `Box`, `Grid(spans=...)` draws a separate
segment for each panel. One `Axis` below the panels labels both.

Use `scale_input(scale, text)` for numeric coordinates in data rows.
Use `scale_value(scale, value)` for a position in points, such as a label
or the moving cursor. It accepts the original text or a numeric coordinate.

- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` puts each
  category at the center of an equal band. Coordinates start at zero in
  the given order. Supply up to 1,000 distinct, nonempty labels.
- `DateTimeScale` accepts two increasing dates (`YYYY-MM-DD`) or RFC 3339
  timestamps such as `2026-12-01T10:30:00.125+02:00`. Dates start at midnight
  UTC. Coordinates are seconds since the first instant. The supported
  interval is about 292 years, with up to nine fractional digits.
  `Axis` formats ticks in UTC. Use `format="%Y-%m-%d"` for dates or
  `format="%H:%M:%S%.3f"` for a clock with milliseconds. To place a tick
  on each calendar month, pass `ticks` with the first day of each month
  converted by `scale_input`.

**Heatmaps and contours**

```ebi-scene
../scenes/heatmap.ebi
```

The [scene](../scenes/heatmap.ebi) shows the same readings as cells and as
bands separated by contour levels. Both share a `ColorScale` with the
`ColorBar`. Use `color_value(scale, value)` for matching labels or markers.
Values outside the domain take the nearest endpoint color.

Choose `palette="viridis"` (default), `"plasma"`, `"inferno"`, `"magma"`,
`"turbo"`, `"coolwarm"` or `"gray"`. Ebi interpolates compact approximations
of these palettes in sRGB. For logarithmic color spacing use
`normalization="log"` with a positive domain. The default is `"linear"`.
Use `vertical=false` for a horizontal color bar.

Pass `x_scale`, `y_scale` and `color_scale` to each chart. Columns and rows
follow increasing x and y values. With a reversed y range, the first row
appears at the bottom.

| Chart | Data |
| --- | --- |
| `Heatmap` | A rectangular list of numeric rows. Each entry fills one cell. |
| `ContourPlot` | A grid of at least two rows and two columns. Samples include the domain endpoints. Give `levels` in increasing order to draw lines with marching squares. Set `filled=true` to color intervals using bilinear interpolation. |
| `Histogram2D` | Records such as `[{x=1, y=2}, {x=2, y=2}]`. Set `bins=[columns, rows]` and map counts to colors. |
| `Hexbin` | The same records and bin counts, with a second grid of hexagons centered at the corners of the first. The outer cells are clipped at the plot edges. |

## Chart guides

- <span id="plot-functions-data-and-annotations"></span>[Functions and data](charts/functions-and-data.md) covers axes, curves, points, and annotations.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Distributions](charts/distributions.md) covers histograms, density estimates, and statistical plots.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3D plots](charts/3d-plots.md) covers 3D trajectories, surfaces, flow fields, and vector fields.
