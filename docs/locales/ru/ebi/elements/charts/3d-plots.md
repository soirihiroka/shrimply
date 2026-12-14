# 3D-графики

```ebi-demo-open
let ax = ThreeDAxes(x_range=[-3, 3, 1], y_range=[-3, 3, 1], z_range=[-2, 2, 1])
fn trajectory(t: Number): List<Number, 3> {
    return [t, 2 * sin(t), 1.5 * cos(2 * t)]
}
let trace = ax.plot_parametric_curve(trajectory, t_range=[-3, 3])
mut heading = -90deg
mut elevation = 90deg
mut depth = 0
sig camera = Camera3D(azimuth=heading, elevation=elevation)
<Scene3D camera={camera} depth={depth}>
    {ax.frame()}
    {trace}
</Scene3D>
<Animation flow="sequence">
    {wait(400ms)}
    <Animation flow="parallel">
        {animate(elevation, to=28deg, duration=1.8s, ease="smootherstep")}
        {animate(heading, to=-45deg, duration=1.8s, ease="smootherstep")}
        {animate(depth, to=1, duration=1.8s, ease="smootherstep")}
    </Animation>
    {animate(heading, to=180deg, duration=3s, ease="smootherstep")}
    <Animation flow="parallel">
        {animate(elevation, to=90deg, duration=2s, ease="smootherstep")}
        {animate(heading, to=270deg, duration=2s, ease="smootherstep")}
        {animate(depth, to=0, duration=2s, ease="smootherstep")}
    </Animation>
</Animation>
```

## Поверхности и серии

| Используйте | Чтобы нарисовать |
| --- | --- |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | Высоту `z = f(x, y)` или точки `[x, y, z]`, возвращаемые `f(u, v)`. |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | Кривую или точки в координатах 3D-данных. |
| `SurfaceGrid`, `Wireframe`, `Path3D`, `Scatter3D`, `Arrow3D` | Геометрию в мировых координатах, например `[20pt, 30pt, 0pt]`. |

Серии внутри одной `Scene3D` разделяют общую камеру. Анимируйте камеру, `depth` или список серий с помощью сигналов. Используйте `SurfaceGrid` для поверхности с динамическими вершинами, задайте `perspective=true` для перспективной проекции и используйте `project3d(point, camera, depth=depth)`, чтобы удерживать вертикально ориентированную 2D-подпись привязанной к 3D-точке. Информацию о сетках и объёмных телах см. в разделе [Scene3D](../scene-3d.md).

`ax.c2p([x, y, z])` преобразует координаты данных в мировые длины, а `ax.p2c(point)` выполняет обратное преобразование.

## Поля потоков и линии тока

`ax.streamline` интегрирует обратный вызов 3D-векторного поля из начальной точки, а `ax.streamlines(f, seeds=...)` трассирует несколько траекторий с общим оформлением. `dt` задаёт шаг интегрирования, `steps` — количество шагов, а `stride` определяет, какие выборки становятся опорными точками кривой. `StreamlineFlash` анимирует след вдоль траектории от прогресса `0` до `1` (`span=1` отрисовывает весь след перед стиранием), а `point_on_path3d` вычисляет мировую позицию вдоль кривой.

```ebi-demo-open
fn lorenz(x: Number, y: Number, z: Number): List<Number, 3> {
    return [10 * (y - x), x * (28 - z) - y, x * y - 8 * z / 3]
}

let ax = ThreeDAxes(x_range=[-32, 32, 8], y_range=[-40, 40, 10], z_range=[0, 52, 10],
    x_length=440pt, y_length=400pt, z_length=215pt)
let blue = Color("blue2")
let gold = Color("yellow2")
let left = ax.streamline(lorenz, seed=[10, 10, 10], dt=0.02, steps=1000, stride=2,
    fill=blue, stroke_width=1.2pt)
let right = ax.streamline(lorenz, seed=[10, 10, 10.001], dt=0.02, steps=1000, stride=2,
    fill=gold, stroke_width=1.2pt)

mut heading = -45deg
sig camera = Camera3D(azimuth=heading, elevation=19deg)

<Scene3D camera={camera}>
    {ax.frame(fill=Color("dark2"), stroke_width=0.8pt)}
    {left}{right}
    {Scatter3D([point_on_path3d(left, 1)], radius=2.4pt, fill=blue)}
    {Scatter3D([point_on_path3d(right, 1)], radius=2.4pt, fill=gold)}
</Scene3D>
animate(heading, to=315deg, duration=12s, ease="linear")
```

## Векторные поля

`ax.vector_field` использует ту же сигнатуру обратного вызова для выборки по сетке и отрисовки стрелок, показывающих направление потока. Стрелки плавно укорачиваются вблизи шага сетки; используйте `max_length` или `vector_scale` для управления длиной стрелок. Используйте `Arrow3D(start, end)` для отдельной стрелки в мировых координатах.

```ebi-demo-open
fn twist(x: Number, y: Number, z: Number): List<Number, 3> {
    let radius_squared = x * x + y * y
    return [-y, x, radius_squared / (1 + radius_squared)]
}

let ax = ThreeDAxes(x_range=[-2, 2, 2], y_range=[-2, 2, 2], z_range=[-2, 2, 2],
    x_length=150pt, y_length=150pt, z_length=150pt)
let field = ax.vector_field(twist, samples=2, vector_scale=0.38, fill=Color("blue2"))
let up = Arrow3D([0pt, 0pt, -74pt], [0pt, 0pt, 93pt], stroke_width=2pt, fill=Color("orange3"))
mut heading = -65deg
sig camera = Camera3D(azimuth=heading, elevation=28deg)
<Scene3D camera={camera}>{field}{up}</Scene3D>
animate(heading, to=295deg, duration=8s, ease="linear")
```
