# Графики

Создавайте системы координат с помощью `Axes()` или `NumberPlane()`, а затем
монтируйте кривые, диаграммы рассеяния, распределения, тепловые карты или
3D-поверхности как элементы Ebi.

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
let amplitude = reflect(1)
fn wave(x: Number, phase: Number): Number {
    return amplitude * sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
animate(phase, to=TAU, duration=3s, ease="linear")
```

В диапазонах вида `[min, max, step]` параметр `step` задаёт шаг делений на осях
и шаг дискретизации для графиков функций. Параметры `x_length` и `y_length`
принимают длины, например `320pt`.

## Общие шкалы, категории и даты

Делитесь экземплярами `LinearScale`, `CategoryScale` или `DateTimeScale` между
панелями, чтобы значения выравнивались, используя `Grid(spans=...)` и общую ось
`Axis`:

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)` преобразует строки категорий или временных меток в
  числовые координаты данных; `scale_value(scale, value)` отображает значения
  данных в позиции в точках.
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` центрирует
  категории в равных полосах, начиная с `0`.
- `DateTimeScale` принимает даты `YYYY-MM-DD` или временные метки RFC 3339 в
  UTC; форматируйте деления на `Axis` с помощью `format="%Y-%m-%d"` или
  `"%H:%M:%S%.3f"`.

## Тепловые карты и изолинии

`Heatmap`, `ContourPlot`, `Histogram2D` и `Hexbin` отображают 2D-данные через
`ColorScale` (`palette`: `"viridis"`, `"plasma"`, `"inferno"`, `"magma"`,
`"turbo"`, `"coolwarm"` или `"gray"`; `normalization`: `"linear"` или `"log"`) и
опциональную шкалу `ColorBar` (`color_value(scale, value)` выбирает цвет
напрямую):

```ebi-scene
scenes/heatmap.ebi
```

| График | Входные данные |
| --- | --- |
| `Heatmap` | Прямоугольная матрица числовых строк (одно значение на ячейку). |
| `ContourPlot` | Сетка отсчётов не меньше 2×2 с возрастающими `levels` (`filled=true` закрашивает полосы). |
| `Histogram2D` | Записи `{x, y}`, сгруппированные в `bins=[columns, rows]`. |
| `Hexbin` | Записи `{x, y}`, сгруппированные по двойной смещённой шестиугольной сетке. |

## Руководства по графикам

- <span id="plot-functions-data-and-annotations"></span>[Функции и данные](charts/functions-and-data.md): 2D-оси, кривые, деформируемые сетки, многолинейные графики и живые сигналы.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Распределения и серии](charts/distributions.md): гистограммы, оценки плотности, ящики с усами / скрипичные диаграммы и многосерийные графики.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3D-графики и поля](charts/3d-plots.md): `ThreeDAxes`, поверхности, линии тока и векторные поля.
