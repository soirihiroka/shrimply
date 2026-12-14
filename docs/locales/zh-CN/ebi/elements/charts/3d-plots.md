# 3D 图表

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

## 曲面与数据系列

| 使用 | 绘制内容 |
| --- | --- |
| `ax.plot_surface(f)`、`ax.plot_parametric_surface(f)` | 高度函数 `z = f(x, y)` 或由 `f(u, v)` 返回的 `[x, y, z]` 点集。 |
| `ax.plot_parametric_curve(f)`、`ax.plot_line_graph(points)`、`ax.scatter(points)` | 3D 数据坐标系中的曲线或散点。 |
| `SurfaceGrid`、`Wireframe`、`Path3D`、`Scatter3D`、`Arrow3D` | 世界坐标系中的几何体，例如 `[20pt, 30pt, 0pt]`。 |

同一个 `Scene3D` 中的数据系列共享其相机。你可以使用信号为相机、`depth` 或数据系列列表制作动画。使用 `SurfaceGrid` 可创建具有动态顶点的曲面；设置 `perspective=true` 可启用透视投影；使用 `project3d(point, camera, depth=depth)` 可将正立的 2D 标签固定到 3D 点上。有关网格和实体，请参阅 [Scene3D](../scene-3d.md)。

`ax.c2p([x, y, z])` 将数据坐标转换为世界长度，而 `ax.p2c(point)` 则执行反向转换。

## 流场与流线

`ax.streamline` 从一个种子点出发对 3D 向量场回调进行积分，而 `ax.streamlines(f, seeds=...)` 则以共享样式追踪多条路径。`dt` 设置积分步长，`steps` 设置步数，`stride` 控制哪些采样点成为曲线锚点。`StreamlineFlash` 沿路径从进度 `0` 到 `1` 播放轨迹动画（`span=1` 表示在擦除前绘制完整轨迹），`point_on_path3d` 用于沿曲线采样世界坐标位置。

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

## 向量场

`ax.vector_field` 使用相同的回调签名对网格进行采样，并绘制指示流向的箭头。箭头在接近网格间距时会平滑缩短；可使用 `max_length` 或 `vector_scale` 控制箭头长度。如需在世界坐标系中绘制单个箭头，请使用 `Arrow3D(start, end)`。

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
