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

Le barre raggruppano le 1.461 temperature massime giornaliere di Seattle dal 2012 al
2015. Regola **Bins** per modificare i raggruppamenti o **Bandwidth** per cambiare quanto
la curva di densità arancione smussa le osservazioni. [Dati NOAA tramite Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

## Scegliere un grafico

| Usa | Per mostrare |
| --- | --- |
| `Scatter`, `LinePlot` | Singoli punti o una serie collegata. |
| `AreaPlot`, `BandPlot` | L'area sotto una serie o tra i relativi valori `low` e `high`. |
| `BoxPlot`, `BoxSummary(values)` | Una distribuzione sintetizzata per quartili. |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Intervalli (bin), una stima smussata, un modello normale o osservazioni cumulative. |
| `Axis`, `Grid`, `Legend` | Tacche, linee della griglia ed etichette. |

`LinearScale` mappa un `domain` di dati su un `range` di coordinate. Usa `DataRange(values)` per ottenere un dominio dai dati. Passa direttamente delle liste oppure trasforma i record con [DataFrame e SQL](../../types/dataframes-and-sql.md) e chiama `.to_list()`.
