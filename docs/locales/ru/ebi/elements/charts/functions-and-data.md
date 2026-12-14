# Функции и данные

```ebi-demo-open
type WeatherDay = {
    date: String, precipitation: Number, temp_max: Number,
    temp_min: Number, wind: Number, weather: String
}
let url = "https://raw.githubusercontent.com/vega/vega/main/docs/data/seattle-weather.csv"
let days = read<List<WeatherDay>>(url)
let ax = NumberPlane(x_range=[-10, 20, 5], y_range=[-5, 40, 5], x_length=330pt, y_length=200pt)
let dates = days.map(fn (day: WeatherDay): String { return day.date })
let points = days.map(fn (day: WeatherDay): List<Number, 2> {
    return [day.temp_min, day.temp_max]
})
let years = [2012, 2013, 2014, 2015].map(fn (year: Number): Element {
    let start = dates.bisect_left("{year}-01-01")
    let end = dates.bisect_left("{year + 1}-01-01")
    return ax.scatter(points.slice(start=start, end=end), radius=1.5pt, fill=Color("blue2"))
})
<Plot axes={ax} edge_axes={true}/>
<Text text="Daily high (°C)" position={[-165pt, -116pt]} font_size={12pt}/>
<Text text="Daily low (°C)" position={[0pt, 125pt]} font_size={12pt}/>
for observations in years {
    observations.fade_in(duration=500ms)
}
wait(1200ms)
years.fade_out(duration=500ms)
```

Наблюдения плавно появляются год за годом. Каждая точка объединяет дневной минимум и максимум из 1 461 метеонаблюдения в Сиэтле за период с 2012 по 2015 год. [Данные NOAA через Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

`read<List<WeatherDay>>` принимает путь относительно проекта или HTTP(S)-URL.
Ebi определяет формат данных по расширению файла в пути URL. Ограниченный кэш
в памяти повторно использует загруженные данные при горячих перезагрузках.
При перезапуске сеанса они загружаются заново.
В браузере сервер должен разрешать кросс-доменные запросы (CORS), если
источник (origin) отличается.

| Используйте | Чтобы нарисовать |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Декартовы оси, прямоугольную сетку, полярную координатную сетку или комплексную плоскость. Вызовите `frame()`, чтобы отобразить их. |
| `NumberLine`, `UnitInterval` | Одиночную подписанную горизонтальную ось. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | Функцию, функцию, возвращающую `[x, y]`, или радиус как функцию угла в радианах. |
| `ax.plot_implicit_curve(f)` | Линию уровня, например `x*x + y*y - 1 = 0`, со значением `level=0` по умолчанию. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Линию, маркеры или столбцы. Каждая пара координат имеет вид `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Область до оси или до `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Производную, первообразную от нижней границы диапазона или секущую с приращениями по осям. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Вспомогательные линии и подписи. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Стрелку из начала координат, стрелки из векторного поля или линии тока в этом поле. |

Используйте `ax.c2p([x, y])`, чтобы позиционировать элемент Ebi по данным.
Для обратного преобразования используйте `ax.p2c([x, y])`. Для логарифмической оси задайте
`x_log_base` или `y_log_base` и используйте положительные границы диапазона. На комплексной
плоскости передавайте `[real, imaginary]`.

Установите `edge_axes=true` у `Plot`, чтобы разместить линейки и подписи делений вдоль
левого и нижнего краёв. Сетка рисуется позади рядов данных.

Передайте сигнал в `points` для `ax.plot_line_graph` или `ax.scatter`, чтобы перемещать данные. Для графика функции передайте второй параметр `Number` в функцию обратного вызова с помощью `parameter=`, как в [примере с волной](../charts.md). Семплированные кривые и изолинии сохраняют точки, вычисленные при создании. Вы можете анимировать положение, поворот, масштаб или непрозрачность получившегося элемента.
