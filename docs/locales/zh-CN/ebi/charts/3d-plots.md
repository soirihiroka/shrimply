# 3D 图表

在 [`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry) 内的 `ThreeDAxes` 上绘制 3D 曲线、曲面、流线和向量场。将 `depth` 从 `0` 动画过渡到 `1`，即可在平面俯视图与完整 3D 投影之间平滑切换：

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

## 曲面与 3D 数据系列

| 方法 | 绘制内容 |
| --- | --- |
| `ax.frame()` | 用于挂载在 `Scene3D` 内的 3D 坐标轴标尺和刻度线。 |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | 高度场 `z = f(x, y)` 或参数曲面 `[x, y, z] = f(u, v)`（传入 `parameter=` 以支持实时信号，并将实时 3D 系列保留在 `Scene3D` 内或 `sig` 绑定中）。 |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | 数据坐标系中的 3D 曲线、折线和点云。 |
| `ax.c2p([x, y, z])`, `ax.p2c(point)` | 在 3D 数据坐标和世界空间长度之间相互转换（用于放置 [3D 实体、箭头或 `project3d` 标签](../elements/scenes.md#3d-scenes-and-geometry)）。 |

## 流场与流线

`ax.streamline(f, seed=..., dt=..., steps=..., stride=...)` 从单个种子点对 3D 速度回调 `[vx, vy, vz] = f(x, y, z)` 进行积分，而 `ax.streamlines(f, seeds=...)` 则以共享样式批量追踪多条流线。`point_on_path3d(curve, progress)` 沿轨迹采样一个世界坐标点，`StreamlineFlash` 则沿轨迹播放移动脉冲动画：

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

`ax.vector_field(f, samples=..., vector_scale=..., max_length=...)` 在规则晶格上采样同一个 3D 回调，并绘制经过缩放的方向箭头，这些箭头会在接近网格间距处平滑缩短：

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
