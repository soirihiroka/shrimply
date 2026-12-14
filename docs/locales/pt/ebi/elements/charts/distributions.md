# Distribuições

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

As barras agrupam as 1.461 temperaturas máximas diárias de Seattle de 2012 a
2015. Ajuste **Intervalos** para alterar os grupos ou **Largura de banda** para alterar o quanto
a curva de densidade laranja suaviza as observações. [Dados da NOAA via Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

## Escolher um gráfico

| Use | Para mostrar |
| --- | --- |
| `Scatter`, `LinePlot` | Pontos individuais ou uma série conectada. |
| `AreaPlot`, `BandPlot` | A área abaixo de uma série ou entre seus valores `low` e `high`. |
| `BoxPlot`, `BoxSummary(values)` | Uma distribuição resumida por quartis. |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Intervalos, uma estimativa suavizada, um modelo normal ou observações cumulativas. |
| `Axis`, `Grid`, `Legend` | Marcações, linhas de grade e rótulos. |

`LinearScale` mapeia um `domain` de dados para um `range` de coordenadas. Use `DataRange(values)` para obter um domínio a partir dos dados. Passe listas diretamente ou transforme registros com [DataFrames e SQL](../../types/dataframes-and-sql.md) e chame `.to_list()`.
