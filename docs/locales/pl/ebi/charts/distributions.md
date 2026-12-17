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

[Źródło zbioru danych](https://vega.github.io/vega-datasets/datasets/seattle_weather/).

## Wybór wykresu statystycznego

`LinearScale` odwzorowuje dziedzinę danych `domain` (lub `DataRange(values)`) na
zakres punktowy `range`.

| Element | Pokazuje |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Liczności/gęstość w przedziałach, gęstość jądrową, krzywą normalną lub dystrybuantę empiryczną (ECDF). |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | Kwartyle lub lustrzaną gęstość (`width`, `bandwidth`, `vertical=false`). |
| `Scatter`, `LinePlot`, `StemPlot` | Punkty, połączone linie (`interpolation="step" | "step_before" | "step_mid"`) lub wykresy łodygowe. |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | Pole do linii bazowej, pasmo `[low, high]` lub słupki błędów `{x, low, high}` (`cap_size=0pt` ukrywa zakończenia). |
| `BarChart`, `StackedAreaPlot`, `PieChart` | Słupki kategorii, serie skumulowane oraz wykresy kołowe lub pierścieniowe (`0 < inner_radius < radius`). |
| `Axis`, `Grid`, `Legend` | Samodzielne osie, linie siatki i legendy. |

## Porównywanie powiązanych serii

```ebi-scene
../scenes/series.ebi
```

- `BarChart` przyjmuje listę lub macierz wierszy serii (`stacked=true` układa
  osobno wartości dodatnie i ujemne; `horizontal=true` używa `x_range`).
- `StackedAreaPlot` układa nieujemne wiersze nad wspólną rosnącą listą `x`.
- `PieChart` renderuje nieujemne udziały; ustaw `inner_radius`, aby uzyskać
  wykres pierścieniowy.
