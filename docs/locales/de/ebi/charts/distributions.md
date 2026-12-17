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

[Datenquelle](https://vega.github.io/vega-datasets/datasets/seattle_weather/).

## Einen statistischen Plot auswählen

`LinearScale` bildet eine Daten-`domain` (oder `DataRange(values)`) auf eine
Punkt-`range` ab.

| Element | Zeigt |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Gruppierte Häufigkeiten/Dichte, Kerndichte, Normalverteilungskurve oder empirische Verteilungsfunktion (ECDF). |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | Quartile oder gespiegelte Dichte (`width`, `bandwidth`, `vertical=false`). |
| `Scatter`, `LinePlot`, `StemPlot` | Punkte, verbundene Linien (`interpolation="step" | "step_before" | "step_mid"`) oder Stiel-Diagramme. |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | Fläche zur Basislinie, `[low, high]`-Band oder `{x, low, high}`-Fehlerbalken (`cap_size=0pt` blendet Endkappen aus). |
| `BarChart`, `StackedAreaPlot`, `PieChart` | Kategoriebalken, gestapelte Reihen sowie Kreis- oder Donut-Diagramme (`0 < inner_radius < radius`). |
| `Axis`, `Grid`, `Legend` | Eigenständige Skalen, Gitterlinien und Legenden. |

## Verwandte Reihen vergleichen

```ebi-scene
../scenes/series.ebi
```

- `BarChart` akzeptiert eine Liste oder eine Matrix aus Reihenzeilen
  (`stacked=true` stapelt positive und negative Werte getrennt; `horizontal=true`
  verwendet `x_range`).
- `StackedAreaPlot` stapelt nichtnegative Zeilen über einer gemeinsamen
  aufsteigenden `x`-Liste.
- `PieChart` stellt nichtnegative Anteile dar; setze `inner_radius` für ein
  Donut-Diagramm.
