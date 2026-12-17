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

[数据集来源](https://vega.github.io/vega-datasets/datasets/seattle_weather/)。

## 选择统计图表

`LinearScale` 将数据 `domain`（或 `DataRange(values)`）映射为点位 `range`。

| 元素 | 显示内容 |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | 分箱频数/密度、核密度估计、正态曲线或经验累积分布函数（ECDF）。 |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | 四分位数或镜像密度（`width`、`bandwidth`、`vertical=false`）。 |
| `Scatter`, `LinePlot`, `StemPlot` | 散点、连线（`interpolation="step" | "step_before" | "step_mid"`）或火柴杆图。 |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | 到基线的面积、`[low, high]` 区间带或 `{x, low, high}` 误差棒（`cap_size=0pt` 隐藏端点帽）。 |
| `BarChart`, `StackedAreaPlot`, `PieChart` | 分类柱状图、堆叠系列以及饼图或环形图（`0 < inner_radius < radius`）。 |
| `Axis`, `Grid`, `Legend` | 独立标尺、网格线和图例。 |

## 比较相关系列

```ebi-scene
../scenes/series.ebi
```

- `BarChart` 接受单个列表或系列行组成的矩阵（`stacked=true` 分别堆叠正值和负值；`horizontal=true` 使用 `x_range`）。
- `StackedAreaPlot` 在共享的递增 `x` 列表上堆叠非负行。
- `PieChart` 渲染非负份额；设置 `inner_radius` 可绘制环形图。
