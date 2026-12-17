# Dağılımlar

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

[Veri kümesi kaynağı](https://vega.github.io/vega-datasets/datasets/seattle_weather/).

## İstatistiksel grafik seçme

`LinearScale`, bir veri `domain`'ini (veya `DataRange(values)`) bir nokta
`range` aralığına eşler.

| Öğe | Ne gösterir |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Gruplanmış sayımlar/yoğunluk, çekirdek yoğunluğu, normal eğri veya ampirik CDF. |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | Çeyrekler veya aynalanmış yoğunluk (`width`, `bandwidth`, `vertical=false`). |
| `Scatter`, `LinePlot`, `StemPlot` | Noktalar, bağlı çizgiler (`interpolation="step" | "step_before" | "step_mid"`) veya gövde grafikleri. |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | Taban çizgisine kadar alan, `[low, high]` bandı veya `{x, low, high}` hata çubukları (`cap_size=0pt` uç başlıkları gizler). |
| `BarChart`, `StackedAreaPlot`, `PieChart` | Kategori çubukları, yığılmış seriler ve pasta veya halka grafikleri (`0 < inner_radius < radius`). |
| `Axis`, `Grid`, `Legend` | Bağımsız cetveller, ızgara çizgileri ve açıklamalar. |

## İlişkili serileri karşılaştırma

```ebi-scene
../scenes/series.ebi
```

- `BarChart`, bir liste veya seri satırlarından oluşan matris kabul eder
  (`stacked=true` pozitif ve negatif değerleri ayrı ayrı yığar;
  `horizontal=true` ise `x_range` kullanır).
- `StackedAreaPlot`, paylaşılan artan bir `x` listesi üzerinde negatif olmayan
  satırları yığar.
- `PieChart`, negatif olmayan payları çizer; halka grafik için `inner_radius`
  ayarlayın.
