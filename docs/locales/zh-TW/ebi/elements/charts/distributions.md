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

長條圖彙整了西雅圖自 2012 年至 2015 年共 1,461 筆每日最高氣溫資料。調整 **Bins** 可變更分組區間，調整 **Bandwidth** 則可控制橘色密度曲線對觀測資料的平滑程度。[透過 Vega Datasets 取得的 NOAA 資料](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

## 選擇圖表類型

| 使用 | 來顯示 |
| --- | --- |
| `Scatter`、`LinePlot` | 個別資料點或相連的數列。 |
| `AreaPlot`、`BandPlot` | 數列下方的區域，或介於其 `low` 與 `high` 值之間的區域。 |
| `BoxPlot`、`BoxSummary(values)` | 以四分位數彙整的資料分布。 |
| `Histogram`、`DensityPlot`、`NormalCurve`、`ECDFPlot` | 分組區間、平滑估計曲線、常態模型或累積觀測資料。 |
| `Axis`、`Grid`、`Legend` | 刻度、格線與圖例標籤。 |

`LinearScale` 會將資料的 `domain` 映射至座標的 `range`。使用 `DataRange(values)` 可從資料中取得值域。可直接傳入清單，或透過 [DataFrames 與 SQL](../../types/dataframes-and-sql.md) 轉換資料紀錄後再呼叫 `.to_list()`。
