# Rozkłady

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

Słupki grupują 1461 dziennych temperatur maksymalnych w Seattle z lat 2012–2015.
Dostosuj **Bins**, aby zmienić przedziały, lub **Bandwidth**, aby zmienić stopień
wygładzenia obserwacji przez pomarańczową krzywą gęstości. [Dane NOAA przez Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

## Wybór wykresu

| Użyj | Aby pokazać |
| --- | --- |
| `Scatter`, `LinePlot` | Pojedyncze punkty lub połączoną serię. |
| `AreaPlot`, `BandPlot` | Obszar poniżej serii lub między wartościami `low` i `high`. |
| `BoxPlot`, `BoxSummary(values)` | Rozkład podsumowany za pomocą kwartyli. |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Przedziały, wygładzone oszacowanie, model normalny lub obserwacje skumulowane. |
| `Axis`, `Grid`, `Legend` | Podziałki, linie siatki i etykiety. |

`LinearScale` mapuje dziedzinę `domain` danych na zakres współrzędnych `range`. Użyj `DataRange(values)`, aby uzyskać dziedzinę na podstawie danych. Przekazuj listy bezpośrednio lub przekształcaj rekordy za pomocą [Ramek danych i SQL](../../types/dataframes-and-sql.md) i wywołuj `.to_list()`.
