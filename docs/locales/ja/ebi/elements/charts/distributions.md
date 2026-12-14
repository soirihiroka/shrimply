# 分布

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

棒グラフは 2012 年から 2015 年までのシアトルにおける 1,461 日分の日最高気温をグループ化したものです。**Bins** を調整するとグループ分けが変わり、**Bandwidth** を調整するとオレンジ色の密度曲線が観測値をどの程度平滑化するかを変更できます。[Vega Datasets 経由の NOAA データ](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

## プロットの選択

| 使用する要素 | 表示内容 |
| --- | --- |
| `Scatter`, `LinePlot` | 個々の点または連結された系列。 |
| `AreaPlot`, `BandPlot` | 系列の下側、または `low` と `high` の値の間の領域。 |
| `BoxPlot`, `BoxSummary(values)` | 四分位数で要約された分布。 |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | ビン、平滑化推定、正規分布モデル、または累積観測値。 |
| `Axis`, `Grid`, `Legend` | 目盛り、グリッド線、ラベル。 |

`LinearScale` はデータの `domain` を座標の `range` にマッピングします。データからドメインを取得するには `DataRange(values)` を使用します。リストを直接渡すか、[DataFrame と SQL](../../types/dataframes-and-sql.md) でレコードを変換して `.to_list()` を呼び出してください。
