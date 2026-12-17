# Распределения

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

[Источник набора данных](https://vega.github.io/vega-datasets/datasets/seattle_weather/).

## Выбор статистического графика

`LinearScale` отображает область данных `domain` (или `DataRange(values)`) в
диапазон точек `range`.

| Элемент | Что показывает |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Сгруппированные частоты/плотность, ядерную оценку плотности, нормальную кривую или эмпирическую функцию распределения (ECDF). |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | Квартили или зеркальную плотность (`width`, `bandwidth`, `vertical=false`). |
| `Scatter`, `LinePlot`, `StemPlot` | Точки, соединённые линии (`interpolation="step" | "step_before" | "step_mid"`) или стеблевые графики. |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | Область до базовой линии, полосу `[low, high]` или планки погрешностей `{x, low, high}` (`cap_size=0pt` скрывает засечки). |
| `BarChart`, `StackedAreaPlot`, `PieChart` | Столбцы категорий, серии с накоплением, круговые или кольцевые диаграммы (`0 < inner_radius < radius`). |
| `Axis`, `Grid`, `Legend` | Отдельные шкалы, линии сетки и легенды. |

## Сравнение связанных серий

```ebi-scene
../scenes/series.ebi
```

- `BarChart` принимает список или матрицу строк серий (`stacked=true` складывает
  положительные и отрицательные значения отдельно; `horizontal=true` использует
  `x_range`).
- `StackedAreaPlot` складывает неотрицательные строки поверх общего
  возрастающего списка `x`.
- `PieChart` отображает неотрицательные доли; задайте `inner_radius` для
  кольцевой диаграммы.
