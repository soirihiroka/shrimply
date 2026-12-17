# 2D- и 3D-сцены

`Scene2D` и `Scene3D` кадрируют элементы или 3D-объекты через анимируемую камеру и предоставляют соответствующие функции проекции, чтобы вертикальные 2D-выноски могли отслеживать точки в мировых координатах.

| Измерение | Контейнер | Камера | Проекция мир ↔ экран |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` и `unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)` (псевдоним `Plot3D`) | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

Оба контейнера являются обычными элементами `Element`, которым можно задавать размеры, обрезать их (`overflow="hidden"`) и размещать внутри [`Box`](../layout.md). Размещайте фиксированные HUD-наложения и неповёрнутые подписи вне контейнера сцены, чтобы поворот и масштабирование камеры не искажали их типографику.

## 2D-сцены и камеры

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)` центрирует точку `target` в области просмотра `Scene2D`. Значение `zoom` должно оставаться положительным; положительный угол `rotation` поворачивает камеру по часовой стрелке (вращая видимое содержимое против часовой стрелки).
- `project2d(point, camera)` переводит точку в 2D-мире в экранные координаты относительно центра области просмотра (для ровных подписей вроде *Finish* выше), а `unproject2d(position, camera)` выполняет обратное преобразование. Обе функции принимают реактивные значения `sig`.
- Внутри или снаружи `Scene2D` используйте [`Attach(...)`](../layout.md#attachments-and-layout-queries), когда один 2D-элемент должен напрямую следовать за границами компоновки другого элемента.

## 3D-сцены и геометрия

Размещайте 3D-тела, меши и [3D-графики](../charts/3d-plots.md) внутри одного `Scene3D`, чтобы они использовали общую живую камеру и буфер глубины WebGPU:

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

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])` применяет равномерное масштабирование, поворот по осям XYZ и перенос именно в этом порядке; любой параметр принимает сигнал.

### Тела, примитивы и меши

| Конструктор | Геометрия |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Параллелепипедные тела. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Криволинейные тела с настраиваемыми `radius` и `samples` (`smooth=true` для `Sphere`, `Torus` или `Dot3D` интерполирует нормали поверхности). |
| `Line3D(start, end)`, `Dot3D(point)`, `Arrow3D(start, end)` | Цилиндрический отрезок, сферический точечный маркер и стрелка с тестом глубины и наконечником, обращённым к экрану. |
| `Mesh3D(points, triangles, normals=...)` | Индексированный треугольный меш (точки `[x, y, z]` в единицах длины, тройки индексов с отсчётом от нуля, необязательные по-вершинные `normals` и необязательные [GPU-шейдеры мешей](../graphics/shaders.md#3d-mesh-shaders)). |
| `SurfaceGrid(points, columns)` | Поверхность с живыми вершинами, построенная по точкам в построчном порядке с фиксированным числом столбцов. |
| `Path3D`, `Scatter3D`, `Wireframe` | 3D-ломаные с экранной толщиной, облака точек и рёбра мешей. |

Тела и меши по умолчанию освещены; передайте `lit=false` для плоского неосвещённого цвета или используйте полупрозрачный `Color` для прозрачности.

### Сочетание 3D-графиков, подписей и шейдеров

- Объекты `ThreeDAxes` (`ax.frame()`, `ax.plot_surface(f)`, `ax.plot_parametric_curve(f)`) монтируются напрямую внутри `Scene3D`, а `ax.c2p([x, y, z])` переводит координаты данных в мировые длины; см. [3D-графики и поля](../charts/3d-plots.md).
- Привяжите `position` подписи к `project3d(world_point, camera, depth=depth)` снаружи `Scene3D`, чтобы она отслеживала 3D-точку, оставаясь плоской на экране.
- См. [GPU-шейдеры](../graphics/shaders.md#3d-mesh-shaders).
