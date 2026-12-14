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

Batang-batang tersebut mengelompokkan 1.461 suhu tertinggi harian di Seattle dari tahun 2012 hingga
2015. Sesuaikan **Bin** untuk mengubah pengelompokan atau **Bandwidth** untuk mengubah seberapa
halus kurva kepadatan oranye meratakan pengamatan. [Data NOAA melalui Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

## Memilih plot

| Gunakan | Untuk menampilkan |
| --- | --- |
| `Scatter`, `LinePlot` | Titik-titik individual atau seri yang terhubung. |
| `AreaPlot`, `BandPlot` | Area di bawah seri atau di antara nilai `low` dan `high`-nya. |
| `BoxPlot`, `BoxSummary(values)` | Distribusi yang dirangkum berdasarkan kuartil. |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Kelompok interval, estimasi yang dihaluskan, model normal, atau pengamatan kumulatif. |
| `Axis`, `Grid`, `Legend` | Tanda skala, garis kisi, dan label. |

`LinearScale` memetakan `domain` data ke `range` koordinat. Gunakan `DataRange(values)` untuk mendapatkan domain dari data. Teruskan daftar secara langsung, atau ubah rekaman dengan [DataFrame dan SQL](../../types/dataframes-and-sql.md) lalu panggil `.to_list()`.
