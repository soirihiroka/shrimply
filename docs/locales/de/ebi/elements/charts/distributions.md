# Verteilungen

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

Die Balken gruppieren Seattles 1.461 tägliche Höchsttemperaturen von 2012 bis
einschließlich 2015. Passe **Bins** an, um die Gruppierung zu ändern, oder
**Bandwidth**, um einzustellen, wie stark die orangefarbene Dichtekurve die
Beobachtungen glättet. [NOAA-Daten über Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

## Einen Plot auswählen

| Verwende | Zur Darstellung von |
| --- | --- |
| `Scatter`, `LinePlot` | Einzelnen Punkten oder einer verbundenen Datenreihe. |
| `AreaPlot`, `BandPlot` | Der Fläche unter einer Datenreihe oder zwischen ihren `low`- und `high`-Werten. |
| `BoxPlot`, `BoxSummary(values)` | Einer durch Quartile zusammengefassten Verteilung. |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Klassen (Bins), einer geglätteten Schätzung, einem Normalmodell oder kumulativen Beobachtungen. |
| `Axis`, `Grid`, `Legend` | Teilstrichen, Rasterlinien und Beschriftungen. |

`LinearScale` bildet einen Datenbereich (`domain`) auf einen Koordinatenbereich
(`range`) ab. Verwende `DataRange(values)`, um einen Bereich aus den Daten zu
ermitteln. Übergib Listen direkt oder transformiere Datensätze mit
[DataFrames und SQL](../../types/dataframes-and-sql.md) und rufe `.to_list()` auf.
