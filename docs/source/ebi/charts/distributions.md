# Distributions

```ebi-demo-open
let xs = LinearScale(domain=[-4, 4], range=[-180pt, 180pt])
let ys = LinearScale(domain=[0, 0.7], range=[92pt, -92pt])
let measured = [-2, -1.5, -1, -0.4, 0, 0.2, 0.7, 1, 1.7, 2]
let bars = <Histogram values={measured} bins={12} normalization="density" x_scale={xs} y_scale={ys} fill="blue4"/>
let estimate = <DensityPlot values={measured} bandwidth={0.5} x_scale={xs} y_scale={ys} fill="orange3"/>
let model = <NormalCurve mean={0} std_dev={1} x_scale={xs} y_scale={ys} shade={false} fill="light3"/>
bars
<Animation>{estimate.create(duration=1s)}{model.create(duration=1s)}</Animation>
wait(500ms)
<Animation>{estimate.uncreate(duration=1s)}{model.uncreate(duration=1s)}</Animation>
```

Try fewer bins or a different bandwidth. The bars show the estimated density
in each bin, the orange curve smooths the estimate, and the light curve shows
the reference model.

## Choose a plot

| Use | To show |
| --- | --- |
| `Scatter`, `LinePlot` | Individual points or a connected series. |
| `AreaPlot`, `BandPlot` | The area below a series or between its `low` and `high` values. |
| `BoxPlot`, `BoxSummary(values)` | A distribution summarized by quartiles. |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Bins, a smoothed estimate, a normal model, or cumulative observations. |
| `Axis`, `Grid`, `Legend` | Ticks, grid lines, and labels. |

`LinearScale` maps a data `domain` to a coordinate `range`. Use `DataRange(values)` to get a domain from the data. Pass lists directly, use a [typed SQL query](../data-and-charts.md#sql-queries), or convert a [DataFrame](../dataframes.md) with `df.select(["x", "y"]).to_list()`.
