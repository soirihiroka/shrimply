# Distribusi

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

[Sumber himpunan data](https://vega.github.io/vega-datasets/datasets/seattle_weather/).

## Memilih plot statistik

`LinearScale` memetakan `domain` data (atau `DataRange(values)`) ke `range`
titik.

| Elemen | Menampilkan |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Frekuensi/kepadatan terkelompok, kepadatan kernel, kurva normal, atau CDF empiris. |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | Kuartil atau kepadatan cermin (`width`, `bandwidth`, `vertical=false`). |
| `Scatter`, `LinePlot`, `StemPlot` | Titik, garis terhubung (`interpolation="step" | "step_before" | "step_mid"`), atau batang tangkai. |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | Area ke garis dasar, pita `[low, high]`, atau batang galat `{x, low, high}` (`cap_size=0pt` menyembunyikan ujung). |
| `BarChart`, `StackedAreaPlot`, `PieChart` | Batang kategori, seri bertumpuk, serta diagram lingkaran atau donat (`0 < inner_radius < radius`). |
| `Axis`, `Grid`, `Legend` | Penggaris mandiri, garis kisi, dan legenda. |

## Bandingkan seri terkait

```ebi-scene
../scenes/series.ebi
```

- `BarChart` menerima daftar atau matriks baris seri (`stacked=true` menumpuk
  nilai positif dan negatif secara terpisah; `horizontal=true` menggunakan
  `x_range`).
- `StackedAreaPlot` menumpuk baris nonnegatif di atas daftar `x` menaik bersama.
- `PieChart` menampilkan porsi nonnegatif; atur `inner_radius` untuk diagram
  donat.
