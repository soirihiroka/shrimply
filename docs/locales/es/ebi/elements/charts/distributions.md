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

Las barras agrupan las 1461 temperaturas máximas diarias de Seattle desde 2012 hasta
2015. Ajusta **Intervalos** para cambiar los grupos o **Ancho de banda** para cambiar cuánto
suaviza las observaciones la curva de densidad naranja. [Datos de la NOAA mediante Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

## Elegir un gráfico

| Usa | Para mostrar |
| --- | --- |
| `Scatter`, `LinePlot` | Puntos individuales o una serie conectada. |
| `AreaPlot`, `BandPlot` | El área bajo una serie o entre sus valores `low` y `high`. |
| `BoxPlot`, `BoxSummary(values)` | Una distribución resumida por cuartiles. |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Intervalos, una estimación suavizada, un modelo normal u observaciones acumuladas. |
| `Axis`, `Grid`, `Legend` | Marcas, líneas de cuadrícula y etiquetas. |

`LinearScale` asigna un `domain` de datos a un `range` de coordenadas. Usa `DataRange(values)` para obtener un dominio a partir de los datos. Pasa listas directamente o transforma registros con [DataFrames y SQL](../../types/dataframes-and-sql.md) y llama a `.to_list()`.
