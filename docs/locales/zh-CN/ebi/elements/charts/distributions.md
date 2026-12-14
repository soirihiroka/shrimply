# 分布图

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

柱状图统计了西雅图 2012 年至 2015 年间的 1,461 个日最高气温数据。调整 **Bins** 可更改分组数量，调整 **Bandwidth** 可更改橙色密度曲线对观测值的平滑程度。[NOAA 数据（来自 Vega Datasets）](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

## 选择图表

| 使用 | 展示内容 |
| --- | --- |
| `Scatter`、`LinePlot` | 独立数据点或连线系列。 |
| `AreaPlot`、`BandPlot` | 系列下方或 `low` 与 `high` 值之间的区域。 |
| `BoxPlot`、`BoxSummary(values)` | 按四分位数汇总的分布情况。 |
| `Histogram`、`DensityPlot`、`NormalCurve`、`ECDFPlot` | 分箱直方图、平滑密度估计、正态分布模型或累积观测分布。 |
| `Axis`、`Grid`、`Legend` | 刻度、网格线和标签。 |

`LinearScale` 将数据定义域（`domain`）映射到坐标值域（`range`）。使用 `DataRange(values)` 可从数据中获取定义域。你可以直接传入列表，或使用 [DataFrame 与 SQL](../../types/dataframes-and-sql.md) 转换记录后调用 `.to_list()`。
