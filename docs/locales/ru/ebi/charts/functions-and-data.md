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

`read<List<T>>(path)` загружает записи CSV, JSON или YAML по относительному пути
или URL. ([Источник набора данных](https://vega.github.io/vega-datasets/datasets/seattle_weather/).)

## Оси и 2D-графики

| Конструкция | Что рисует |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Декартовы оси, координатные сетки, полярные направляющие или комплексные плоскости (`[real, imag]`). Вызывайте `.frame()` при монтировании вне `Plot`. |
| `NumberLine`, `UnitInterval` | Одиночная горизонтальная ось. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`, `[x, y] = f(t)` или полярная `r = f(theta)` в радианах (`progress` и `span` в `0..1` рисуют часть параметрической/полярной кривой). |
| `ax.plot_implicit_curve(f, level=0)` | Неявная кривая `f(x, y) = level`. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Ломаные, точки рассеяния или столбцы по парам `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Область до оси или до `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Производная, интеграл от нижней границы или треугольник наклона секущей. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Координатные направляющие и подписи. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Вектор из начала координат, 2D-поле стрелок или 2D-линии тока. |

- `ax.c2p([x, y])` и `ax.p2c([px, py])` преобразуют между координатами данных и точками холста.
- Задайте `x_log_base` или `y_log_base` для логарифмических осей (положительные диапазоны), а `edge_axes=true` на `Plot` — чтобы расположить линейки вдоль левого и нижнего краёв.

## Деформируемые сетки и пути

`ax.deform_grid(f)` и `ax.deform_path(f, points=..., closed=true)` искажают
линии сетки или ломаные по отображению `f([x, y]) -> [x2, y2]` по мере того, как
`progress` меняется от `0` до `1` (увеличьте `samples=32` для более крутых
изгибов):

```ebi-scene
../scenes/deform.ebi
```

## Сравнение нескольких кривых

`ax.plot_line_collection(lines, colors=..., y_offset=...)` рисует несколько
кривых `[x, y]` с опциональным вертикальным смещением. `ax.scatter` принимает
списки `colors` и `radii` для каждой точки (или единые `fill` и `radius`):

```ebi-scene
../scenes/dense.ebi
```

## Анимация данных

Передавайте сигналы в `points`, `level`, `dx`, `x` или `bandwidth` (сохраняя
счётчики вроде `bins` и `samples` целочисленными) или привязывайте
`sig ax = Axes(x_range=[-extent, extent])`, чтобы масштабировать оси и серии
вместе. Для дискретизируемых функций передавайте `parameter=value`, чтобы
передавать живой завершающий аргумент `Number` в функцию обратного вызова:

```ebi-scene
../scenes/live_contour.ebi
```
