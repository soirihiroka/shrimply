# Графики

Начните с `Axes()` для графика или `NumberPlane()` для координатной сетки. Одни и те же координаты задают положение кривых, маркеров, направляющих и подписей. Эти визуальные элементы являются элементами Ebi, которые можно размещать и анимировать.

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

Изменяйте **Amplitude**, чтобы увидеть, как кривая и маркер движутся вместе. Их координаты вычисляются из одного и того же сигнала. Перемещение `Plot` перемещает его оси и все дочерние элементы целиком. Каждую серию также можно смонтировать и анимировать как отдельный элемент. График использует диапазон оси X, если вы не задали отдельный `x_range`. Для осей третье значение диапазона задаёт шаг делений. В диапазоне выборки графика оно управляет шагом дискретизации. Длины Ebi, такие как `320pt`, задают `x_length` и `y_length`.

## Руководства по графикам

- <span id="plot-functions-data-and-annotations"></span>[Функции и данные](charts/functions-and-data.md) охватывает оси, кривые, точки и аннотации.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Распределения](charts/distributions.md) охватывает гистограммы, оценки плотности и статистические графики.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3D-графики](charts/3d-plots.md) охватывает 3D-траектории, поверхности, поля потоков и векторные поля.
