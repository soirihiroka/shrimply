# Distributions

```ebi-demo-open
type WeatherDay = {
    date: String, precipitation: Number, temp_max: Number,
    temp_min: Number, wind: Number, weather: String
}
let url = "https://raw.githubusercontent.com/vega/vega/main/docs/data/seattle-weather.csv"
let days = read<List<WeatherDay>>(url)
let highs = days.map(fn (day: WeatherDay): Number { return day.temp_max })
let bins = reflect(18)
let bandwidth = reflect(2)
let xs = LinearScale(domain=[-5, 40], range=[-180pt, 180pt])
let ys = LinearScale(domain=[0, 0.08], range=[80pt, -80pt])
let bars = <Histogram values={highs} bins={bins} normalization="density" x_scale={xs} y_scale={ys} fill="blue4"/>
let estimate = <DensityPlot values={highs} bandwidth={bandwidth} x_scale={xs} y_scale={ys} fill="orange3" shade={false}/>
let ax = NumberPlane(x_range=[-5, 40, 5], y_range=[0, 0.08, 0.02], x_length=360pt, y_length=160pt)
<Plot axes={ax} edge_axes={true} font_size={10pt}>
    {bars}
    {estimate}
</Plot>
<Text text="Density" position={[-180pt, -98pt]} font_size={12pt}/>
<Text text="Daily high (°C)" position={[0pt, 104pt]} font_size={12pt}/>
estimate.create(duration=1s)
wait(500ms)
estimate.uncreate(duration=1s)
```

The bars group Seattle’s 1,461 daily high temperatures from 2012 through
2015. Adjust **Bins** to change the groups or **Bandwidth** to change how
much the orange density curve smooths the observations. [NOAA data via Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

## Choose a plot

| Use | To show |
| --- | --- |
| `Scatter`, `LinePlot`, `StemPlot` | Individual points, a connected series, or markers on stems from a baseline. |
| `ErrorBarPlot` | Capped intervals using the same `{x, low, high}` records as `BandPlot`. Set `cap_size=0pt` to hide caps. |
| `BarChart`, `StackedAreaPlot`, `PieChart` | Comparisons between categories, quantities over time, and shares of a total. |
| `AreaPlot`, `BandPlot` | The area below a series or between its `low` and `high` values. |
| `BoxPlot`, `BoxSummary(values)` | A distribution summarized by quartiles. |
| `ViolinPlot` | A mirrored density along a `scale`. Choose `width` for the widest part, `bandwidth` for smoothing and `vertical=false` for a horizontal violin. |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Bins, a smoothed estimate, a normal model, or cumulative observations. |
| `Axis`, `Grid`, `Legend` | Ticks, grid lines, and labels. |

`LinearScale` maps a data `domain` to a coordinate `range`. Use `DataRange(values)` to get a domain from the data. Pass lists directly, or transform records with [DataFrames and SQL](../../types/dataframes-and-sql.md) and call `.to_list()`.

**Compare related series**

```ebi-scene
../../scenes/series.ebi
```

The [scene](../../scenes/series.ebi) follows online and in-store sales across
four quarters. Each row of `sales` is one series, and each column is one
quarter. The same colors identify the series in the bars, areas, legend and
fourth-quarter donut.

- `BarChart` accepts one list of values or a matrix with equal row lengths.
  Multiple series appear side by side. With `stacked=true`, values add to the
  baseline, with positive and negative stacks accumulating separately.
  Set `horizontal=true` for horizontal bars. Use `x_range` for their value
  axis and `y_range` for vertical bars.
- `StackedAreaPlot` takes nonnegative series and a shared list of strictly
  increasing `x` values. Supply one color per series to match a `Legend`.
- `PieChart` accepts nonnegative values with a positive sum. A positive
  `inner_radius` smaller than `radius` turns the pie into a donut.

The last view shows the totals with illustrative error bars and a violin.
`Scatter` accepts one entry per observation in `colors` and `radii`. Use
`radius` for a uniform size. For stepped lines and areas, set `interpolation`
to `"step"` to hold the previous value, `"step_before"` to take the next
value, or `"step_mid"` to switch halfway between consecutive x coordinates.
