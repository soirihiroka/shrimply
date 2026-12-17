# 分布圖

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

[資料集來源](https://vega.github.io/vega-datasets/datasets/seattle_weather/)。

## 選擇統計圖表

`LinearScale` 會將資料的 `domain`（或 `DataRange(values)`）對應到點位的 `range`。

| 元素 | 顯示內容 |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | 分箱計數／密度、核密度估計、常態曲線或經驗累積分布函式（ECDF）。 |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | 四分位數或鏡像密度（`width`、`bandwidth`、`vertical=false`）。 |
| `Scatter`, `LinePlot`, `StemPlot` | 散佈點、連線（`interpolation="step" | "step_before" | "step_mid"`）或火柴棒圖。 |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | 至基準線的面積、`[low, high]` 區帶或 `{x, low, high}` 誤差線（`cap_size=0pt` 會隱藏端帽）。 |
| `BarChart`, `StackedAreaPlot`, `PieChart` | 類別長條圖、堆疊數列以及圓餅圖或環圈圖（`0 < inner_radius < radius`）。 |
| `Axis`, `Grid`, `Legend` | 獨立尺規、網格線與圖例。 |

## 比較相關數列

```ebi-scene
../scenes/series.ebi
```

- `BarChart` 接受單一清單或數列列組成的矩陣（`stacked=true` 會分別堆疊正值與負值；`horizontal=true` 則使用 `x_range`）。
- `StackedAreaPlot` 會在共用的遞增 `x` 清單上堆疊非負列。
- `PieChart` 會繪製非負比例；設定 `inner_radius` 即可繪製環圈圖。
