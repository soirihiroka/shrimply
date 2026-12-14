# 3D 플롯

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

## 곡면과 시리즈

| 사용 | 그리는 대상 |
| --- | --- |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | 높이 `z = f(x, y)` 또는 `f(u, v)`가 반환하는 점 `[x, y, z]`입니다. |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | 3D 데이터 좌표계의 곡선 또는 점입니다. |
| `SurfaceGrid`, `Wireframe`, `Path3D`, `Scatter3D`, `Arrow3D` | `[20pt, 30pt, 0pt]` 같은 월드 좌표계의 기하 도형입니다. |

하나의 `Scene3D` 안에 있는 시리즈들은 동일한 카메라를 공유합니다. 시그널을 사용해
카메라, `depth` 또는 시리즈 목록을 애니메이션하세요. 실시간으로 정점이 변하는 곡면에는
`SurfaceGrid`를 사용하고, 원근 투영에는 `perspective=true`를 설정하며, 3D 점에
똑바로 선 2D 레이블을 부착된 상태로 유지하려면 `project3d(point, camera, depth=depth)`를
사용하세요. 메시와 입체 도형에 대해서는 [Scene3D](../scene-3d.md)를 참고하세요.

`ax.c2p([x, y, z])`는 데이터 좌표를 월드 길이로 변환하고, `ax.p2c(point)`는
그 반대로 변환합니다.

## 유동장과 유선

`ax.streamline`은 시작점(seed point)에서 3D 벡터장 콜백을 적분하며,
`ax.streamlines(f, seeds=...)`는 동일한 스타일로 여러 경로를 추적합니다. `dt`는
적분 간격, `steps`는 단계 수, `stride`는 어떤 샘플이 곡선의 앵커가 될지 제어합니다.
`StreamlineFlash`는 진행률 `0`에서 `1`까지 경로를 따라 궤적을 애니메이션하며(`span=1`은
지워지기 전에 전체 궤적을 그립니다), `point_on_path3d`는 곡선을 따라 월드 위치를 샘플링합니다.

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

## 벡터장

`ax.vector_field`는 동일한 콜백 시그니처를 사용하여 격자를 샘플링하고 흐름 방향을
보여주는 화살표를 그립니다. 화살표는 격자 간격 근처에서 부드럽게 짧아지며, 화살표 길이를
제어하려면 `max_length` 또는 `vector_scale`을 사용하세요. 월드 좌표계에서 개별 화살표를
그리려면 `Arrow3D(start, end)`를 사용하세요.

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
