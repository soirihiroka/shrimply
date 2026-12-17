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

[Fonte do conjunto de dados](https://vega.github.io/vega-datasets/datasets/seattle_weather/).

## Escolher um gráfico estatístico

`LinearScale` mapeia um `domain` de dados (ou `DataRange(values)`) para um
`range` em pontos.

| Elemento | Mostra |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Contagens/densidade por intervalo, densidade por núcleo, curva normal ou FDA empírica. |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | Quartis ou densidade espelhada (`width`, `bandwidth`, `vertical=false`). |
| `Scatter`, `LinePlot`, `StemPlot` | Pontos, linhas conectadas (`interpolation="step" | "step_before" | "step_mid"`) ou hastes. |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | Área até a linha de base, faixa `[low, high]` ou barras de erro `{x, low, high}` (`cap_size=0pt` oculta as extremidades). |
| `BarChart`, `StackedAreaPlot`, `PieChart` | Barras por categoria, séries empilhadas e gráficos de pizza ou rosca (`0 < inner_radius < radius`). |
| `Axis`, `Grid`, `Legend` | Réguas independentes, linhas de grade e legendas. |

## Comparar séries relacionadas

```ebi-scene
../scenes/series.ebi
```

- `BarChart` aceita uma lista ou matriz de linhas de séries (`stacked=true`
  empilha valores positivos e negativos separadamente; `horizontal=true` usa
  `x_range`).
- `StackedAreaPlot` empilha linhas não negativas sobre uma lista `x` crescente
  compartilhada.
- `PieChart` renderiza fatias não negativas; defina `inner_radius` para um
  gráfico de rosca.
