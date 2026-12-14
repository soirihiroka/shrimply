# Scene3D

Разместите 3D-объекты внутри `Scene3D`, чтобы дать им общую камеру и буфер глубины. Позиционируйте получившийся слой на холсте с помощью тех же элементов управления компоновкой и анимацией, что и у Box.

```ebi-demo-open
let block = Cube(84pt, fill=Color("blue2"))
let ball = Sphere(radius=39pt, samples=28, smooth=true, fill=Color("orange2"))
let ring = Torus(radius=62pt, tube_radius=12pt, samples=28, smooth=false, fill=Color("green3"))
let center = [72pt, 0pt, 0pt]
mut spin = 0deg
mut heading = -75deg
sig camera = Camera3D(azimuth=heading, elevation=22deg, zoom=0.82, perspective=true)
<Scene3D camera={camera}>
    {Transform3D(block, translation=[-101pt, 0pt, 0pt], rotation=[0deg, spin, spin])}
    {Transform3D(ball, translation=center)}
    {Transform3D(ring, translation=center, rotation=[68deg + spin, 0deg, 0deg])}
</Scene3D>
<Animation flow="parallel">
    {animate(spin, to=360deg, duration=6s, ease="linear")}
    <Animation flow="sequence">
        {animate(heading, to=-105deg, duration=3s, ease="smootherstep")}
        {animate(heading, to=-75deg, duration=3s, ease="smootherstep")}
    </Animation>
</Animation>
```

`Transform3D` применяет равномерное масштабирование, поворот по x/y/z, затем перенос. Для любого входа трансформации можно использовать сигнал. Камера принимает `azimuth`, `elevation`, `roll`, `target`, `zoom` и `focal_distance`. Включите `perspective` для перспективной проекции.

## Геометрия

| Используйте | Чтобы построить |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Прямоугольные тела. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Круглые тела с настраиваемым радиусом и разрешением семплирования. |
| `Line3D(start, end)`, `Dot3D(point)` | Цилиндрический отрезок или сферический маркер в мировой точке. |
| `Arrow3D(start, end)` | Стрелку с тестом глубины и наконечником, повёрнутым к экрану. |
| `Mesh3D(points, triangles)` | Меш с индексами треугольников, отсчитываемыми от нуля. Каждая точка имеет вид `[x, y, z]` в единицах длины. |
| `SurfaceGrid(points, columns)` | Поверхность из строк точек с фиксированным числом столбцов. |
| `Path3D`, `Scatter3D`, `Wireframe` | Траектории с экранной толщиной, маркеры и рёбра меша. |

Твёрдые тела и индексированные меши по умолчанию затеняются. Используйте `smooth=true` для `Sphere`, `Torus` или `Dot3D`, чтобы интерполировать освещение по поверхности. `Mesh3D` может задавать по одному направлению в `normals` для каждой вершины. В демо-примере сфера с гладким затенением размещается в центре тора с плоским затенением. Куб также имеет плоское затенение. Передайте `lit=false`, чтобы сохранить заданный цвет заливки. Используйте цвет с альфа-каналом для полупрозрачности. WebGPU определяет видимость непрозрачных объектов по каждому семплу и смешивает полупрозрачную геометрию с помощью взвешенного смешивания.

## Размещение графиков и аннотаций в сцене

`ThreeDAxes.frame()`, `ax.plot_surface(f)` и `ax.plot_parametric_curve(f)` создают объекты для той же `Scene3D`. Используйте `ax.c2p([x, y, z])`, чтобы размещать тела по координатам данных. Подробнее о переходах камеры, поверхностях, линиях тока и векторных полях см. в разделе [3D-графики](charts/3d-plots.md).

Чтобы вертикально ориентированная подпись следовала за точкой в сцене, используйте `project3d(point, camera, depth=depth)` для её 2D-положения. Разместите подпись прямо на холсте, чтобы её положение не зависело от камеры.

## Шейдеры мешей

Установите `opaque = true` для `Mesh3D`, чей фрагментный шейдер или заливка всегда выводят
полностью непрозрачный цвет, чтобы WebGPU мог пропустить проход прозрачности.

```ebi-demo-open
fn stretch(ctx: VertexContext): List<Length, 3> {
    let p = ctx.position
    return [p[0], p[1], p[2] * 1.4]
}

fn shade(ctx: FragmentContext): Color {
    let light = 0.25 + 0.75 * max(0, ctx.normal[0] * 0.6 + ctx.normal[2] * 0.8)
    return Rgb(0.3 * light, 0.7 * light, light)
}

let ball = Sphere(radius=54pt, smooth=true)
<Scene3D>
    {Mesh3D(ball.points, ball.triangles, normals=ball.normals, vertex=stretch, fragment=shade)}
</Scene3D>
```

### Анимированный океан

GPU генерирует три уровня меша с шириной 289, 145 и 73 вершины.
Треугольники соединяют соседние уровни вдоль их общих границ. Волновые полосы затухают
по мере того, как их длины волн приближаются к локальному шагу меша или пикселя.
Мягкая длинная зыбь лежит в основе двух более сильных
полос среднего масштаба и более мелкого слоя геометрической ряби. Для длинной зыби и
основных волн используется улучшенный шум Перлина, а для вторичных волн и ряби —
симплекс-шум. Симплексное искажение варьирует шаг и направление
гребней. Вершинный шейдер смещает меш и вычисляет подповерхностное
рассеяние для гребней на контровом свету. Фрагментный шейдер использует то же волновое поле
для нормали поверхности, добавляет прерывистые барашки на высоких гребнях и использует
`FragmentContext.pixel_size` для фильтрации восьми октав симплекс-ряби.
Небо и френелевские отражения семплируются из одной и той же удалённо загруженной HDR-панорамы.

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Исходный код сцены](../scenes/mesh_shaders.ebi) ·
[HDRI Kloppenheim 06 (Pure Sky), CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Октавы шума в Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
