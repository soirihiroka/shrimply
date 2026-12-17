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

[データセット出典](https://vega.github.io/vega-datasets/datasets/seattle_weather/)。

## 統計プロットの選択

`LinearScale` はデータの `domain`（または `DataRange(values)`）をポイントの `range` へマッピングします。

| 要素 | 表示内容 |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | ビン集計／密度、カーネル密度、正規分布曲線、経験累積分布関数（ECDF）。 |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | 四分位数または対称密度（`width`、`bandwidth`、`vertical=false`）。 |
| `Scatter`, `LinePlot`, `StemPlot` | 散布点、折れ線（`interpolation="step" | "step_before" | "step_mid"`）、ステムプロット。 |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | 基準線までの面、`[low, high]` の帯域、`{x, low, high}` のエラーバー（`cap_size=0pt` でキャップ非表示）。 |
| `BarChart`, `StackedAreaPlot`, `PieChart` | カテゴリ棒グラフ、積み上げ系列、円グラフまたはドーナツグラフ（`0 < inner_radius < radius`）。 |
| `Axis`, `Grid`, `Legend` | 独立した目盛り軸、グリッド線、凡例。 |

## 関連する系列を比較する

```ebi-scene
../scenes/series.ebi
```

- `BarChart` はリストまたは系列行の行列を受け付けます（`stacked=true` は正の値と負の値を別々に積み上げ、`horizontal=true` は `x_range` を使用します）。
- `StackedAreaPlot` は共通の昇順 `x` リスト上に非負の行を積み上げます。
- `PieChart` は非負の割合を描画します。ドーナツグラフにするには `inner_radius` を設定します。
