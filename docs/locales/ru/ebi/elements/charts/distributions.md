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

Столбцы группируют 1461 суточную максимальную температуру в Сиэтле с 2012 по 2015 год. Настройте **Bins**, чтобы изменить группировку, или **Bandwidth**, чтобы изменить степень сглаживания наблюдений оранжевой кривой плотности. [Данные NOAA через Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

## Выбор графика

| Используйте | Чтобы показать |
| --- | --- |
| `Scatter`, `LinePlot` | Отдельные точки или соединённую серию. |
| `AreaPlot`, `BandPlot` | Область под серией или между её значениями `low` и `high`. |
| `BoxPlot`, `BoxSummary(values)` | Распределение, обобщённое по квартилям. |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Интервалы (бины), сглаженную оценку, нормальную модель или кумулятивные наблюдения. |
| `Axis`, `Grid`, `Legend` | Деления, линии сетки и подписи. |

`LinearScale` отображает область определения данных `domain` в диапазон координат `range`. Используйте `DataRange(values)`, чтобы получить область определения из данных. Передавайте списки напрямую либо преобразуйте записи с помощью [DataFrames и SQL](../../types/dataframes-and-sql.md) и вызывайте `.to_list()`.
