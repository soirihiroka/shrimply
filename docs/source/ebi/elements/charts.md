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
