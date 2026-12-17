# Charts

Build coordinate systems with `Axes()` or `NumberPlane()`, then mount curves,
scatter plots, distributions, heatmaps, or 3D surfaces as Ebi elements.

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

In `[min, max, step]` ranges, `step` sets tick spacing on axes and sampling
spacing on plotted functions. `x_length` and `y_length` take lengths such as
`320pt`.

## Shared scales, categories, and dates

Share `LinearScale`, `CategoryScale`, or `DateTimeScale` instances across panels
so values align, using `Grid(spans=...)` and a shared `Axis`:

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)` converts category or timestamp strings to numeric
  data coordinates; `scale_value(scale, value)` maps data values to point
  positions.
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` centers
  categories in equal bands starting at `0`.
- `DateTimeScale` accepts `YYYY-MM-DD` dates or RFC 3339 timestamps in UTC;
  format ticks on `Axis` with `format="%Y-%m-%d"` or `"%H:%M:%S%.3f"`.

## Heatmaps and contours

`Heatmap`, `ContourPlot`, `Histogram2D`, and `Hexbin` map 2D data through a
`ColorScale` (`palette`: `"viridis"`, `"plasma"`, `"inferno"`, `"magma"`,
`"turbo"`, `"coolwarm"`, or `"gray"`; `normalization`: `"linear"` or `"log"`)
and optional `ColorBar` (`color_value(scale, value)` samples a color directly):

```ebi-scene
scenes/heatmap.ebi
```

| Chart | Input data |
| --- | --- |
| `Heatmap` | Rectangular matrix of numeric rows (one value per cell). |
| `ContourPlot` | 2×2+ sample grid with ascending `levels` (`filled=true` shades bands). |
| `Histogram2D` | `{x, y}` records binned into `bins=[columns, rows]`. |
| `Hexbin` | `{x, y}` records binned over dual offset hex grids. |

## Chart guides

- <span id="plot-functions-data-and-annotations"></span>[Functions and Data](charts/functions-and-data.md): 2D axes, curves, deformable grids, multi-trace plots, and live signals.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Distributions and Series](charts/distributions.md): histograms, density estimates, box/violin plots, and multi-series charts.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3D Plots and Fields](charts/3d-plots.md): `ThreeDAxes`, surfaces, streamlines, and vector fields.
