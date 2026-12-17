# Distribuzioni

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

[Fonte del dataset](https://vega.github.io/vega-datasets/datasets/seattle_weather/).

## Scegliere un grafico statistico

`LinearScale` mappa un `domain` di dati (o `DataRange(values)`) su un `range` in
punti.

| Elemento | Mostra |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Conteggi/densità in classi, densità kernel, curva normale o CDF empirica. |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | Quartili o densità speculare (`width`, `bandwidth`, `vertical=false`). |
| `Scatter`, `LinePlot`, `StemPlot` | Punti, linee collegate (`interpolation="step" | "step_before" | "step_mid"`) o diagrammi a stelo. |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | Area rispetto alla linea di base, banda `[low, high]` o barre di errore `{x, low, high}` (`cap_size=0pt` nasconde i terminali). |
| `BarChart`, `StackedAreaPlot`, `PieChart` | Barre per categoria, serie impilate e grafici a torta o ad anello (`0 < inner_radius < radius`). |
| `Axis`, `Grid`, `Legend` | Righelli autonomi, linee di griglia e legende. |

## Confrontare serie correlate

```ebi-scene
../scenes/series.ebi
```

- `BarChart` accetta un elenco o una matrice di righe di serie (`stacked=true`
  impila separatamente valori positivi e negativi; `horizontal=true` usa
  `x_range`).
- `StackedAreaPlot` impila righe non negative su un elenco `x` crescente
  condiviso.
- `PieChart` visualizza quote non negative; imposta `inner_radius` per un
  grafico ad anello.
