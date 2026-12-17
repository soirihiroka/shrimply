# Distribuciones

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

[Fuente del conjunto de datos](https://vega.github.io/vega-datasets/datasets/seattle_weather/).

## Elegir un gráfico estadístico

`LinearScale` asigna un `domain` de datos (o `DataRange(values)`) a un `range`
en puntos.

| Elemento | Muestra |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Conteos/densidad en intervalos, densidad por núcleo, curva normal o FDA empírica. |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | Cuartiles o densidad reflejada (`width`, `bandwidth`, `vertical=false`). |
| `Scatter`, `LinePlot`, `StemPlot` | Puntos, líneas conectadas (`interpolation="step" | "step_before" | "step_mid"`) o tallos. |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | Área hasta la línea base, banda `[low, high]` o barras de error `{x, low, high}` (`cap_size=0pt` oculta los remates). |
| `BarChart`, `StackedAreaPlot`, `PieChart` | Barras por categoría, series apiladas y gráficos circulares o de anillo (`0 < inner_radius < radius`). |
| `Axis`, `Grid`, `Legend` | Reglas independientes, líneas de cuadrícula y leyendas. |

## Comparar series relacionadas

```ebi-scene
../scenes/series.ebi
```

- `BarChart` acepta una lista o una matriz de filas de series (`stacked=true`
  apila por separado valores positivos y negativos; `horizontal=true` usa
  `x_range`).
- `StackedAreaPlot` apila filas no negativas sobre una lista `x` ascendente
  compartida.
- `PieChart` representa proporciones no negativas; define `inner_radius` para un
  gráfico de anillo.
