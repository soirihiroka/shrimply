# Functions and Data

```ebi-demo-open
type WeatherDay = {
    date: String, precipitation: Number, temp_max: Number,
    temp_min: Number, wind: Number, weather: String
}
let url = "https://raw.githubusercontent.com/vega/vega/main/docs/data/seattle-weather.csv"
let days = read<List<WeatherDay>>(url)
let ax = NumberPlane(x_range=[-10, 20, 5], y_range=[-5, 40, 5], x_length=330pt, y_length=200pt)
let dates = days.map(fn (day: WeatherDay): String { return day.date })
let points = days.map(fn (day: WeatherDay): List<Number, 2> {
    return [day.temp_min, day.temp_max]
})
let years = [2012, 2013, 2014, 2015].map(fn (year: Number): Element {
    let start = dates.bisect_left("{year}-01-01")
    let end = dates.bisect_left("{year + 1}-01-01")
    return ax.scatter(points.slice(start=start, end=end), radius=1.5pt, fill=Color("blue2"))
})
<Plot axes={ax} edge_axes={true}/>
<Text text="Daily high (°C)" position={[-165pt, -116pt]} font_size={12pt}/>
<Text text="Daily low (°C)" position={[0pt, 125pt]} font_size={12pt}/>
for observations in years {
    observations.fade_in(duration=500ms)
}
wait(1200ms)
years.fade_out(duration=500ms)
```

`read<List<T>>(path)` loads CSV, JSON, or YAML records from a relative path or
URL. ([Dataset source](https://vega.github.io/vega-datasets/datasets/seattle_weather/).)

## Axes and 2D plots

| Construct | Draws |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Cartesian axes, coordinate grids, polar guides, or complex planes (`[real, imag]`). Call `.frame()` when mounting outside `Plot`. |
| `NumberLine`, `UnitInterval` | Single horizontal axis. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`, `[x, y] = f(t)`, or polar `r = f(theta)` in radians (`progress` and `span` in `0..1` draw partial parametric/polar curves). |
| `ax.plot_implicit_curve(f, level=0)` | Implicit curve `f(x, y) = level`. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Polylines, scatter points, or bars from `[x, y]` pairs. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Area to the axis or to `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Derivative, integral from the lower bound, or secant slope triangle. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Coordinate guides and labels. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Vector from the origin, 2D arrow field, or 2D streamlines. |

- `ax.c2p([x, y])` and `ax.p2c([px, py])` convert between data coordinates and canvas points.
- Set `x_log_base` or `y_log_base` for logarithmic axes (positive ranges), and `edge_axes=true` on `Plot` to place rulers along the left and bottom edges.

## Deformable grids and paths

`ax.deform_grid(f)` and `ax.deform_path(f, points=..., closed=true)` warp grid
lines or polylines by `f([x, y]) -> [x2, y2]` as `progress` moves from `0` to
`1` (increase `samples=32` for tighter bends):

```ebi-scene
../scenes/deform.ebi
```

## Compare multiple traces

`ax.plot_line_collection(lines, colors=..., y_offset=...)` draws multiple
`[x, y]` traces with optional vertical separation. `ax.scatter` accepts
per-point `colors` and `radii` lists (or a single `fill` and `radius`):

```ebi-scene
../scenes/dense.ebi
```

## Animate the data

Pass signals to `points`, `level`, `dx`, `x`, or `bandwidth` (keeping counts
such as `bins` and `samples` integral), or bind
`sig ax = Axes(x_range=[-extent, extent])` to zoom axes and series together.
For sampled functions, pass `parameter=value` to forward a live trailing
`Number` argument to the callback:

```ebi-scene
../scenes/live_contour.ebi
```
