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

[Dataset source](https://vega.github.io/vega-datasets/datasets/seattle_weather/).

## Choose a statistical plot

`LinearScale` maps a data `domain` (or `DataRange(values)`) to a point `range`.

| Element | Shows |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Binned counts/density, kernel density, normal curve, or empirical CDF. |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | Quartiles or mirrored density (`width`, `bandwidth`, `vertical=false`). |
| `Scatter`, `LinePlot`, `StemPlot` | Points, connected lines (`interpolation="step" | "step_before" | "step_mid"`), or stems. |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | Area to baseline, `[low, high]` band, or `{x, low, high}` error bars (`cap_size=0pt` hides caps). |
| `BarChart`, `StackedAreaPlot`, `PieChart` | Category bars, stacked series, and pies or donuts (`0 < inner_radius < radius`). |
| `Axis`, `Grid`, `Legend` | Standalone rulers, grid lines, and legends. |

## Compare related series

```ebi-scene
../scenes/series.ebi
```

- `BarChart` accepts a list or a matrix of series rows (`stacked=true` stacks
  positive and negative values separately; `horizontal=true` uses `x_range`).
- `StackedAreaPlot` stacks nonnegative rows over a shared ascending `x` list.
- `PieChart` renders nonnegative shares; set `inner_radius` for a donut.
