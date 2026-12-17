# 3D 플롯

[`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry) 내부의 `ThreeDAxes`
위에 3D 곡선, 곡면, 유선 및 벡터장을 플롯하세요. `depth`를 `0`에서 `1`로
애니메이션하면 위에서 내려다본 평면 차트에서 완전한 3D 투영으로 부드럽게
전환됩니다.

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

## 곡면과 3D 시리즈

| 메서드 | 그리는 요소 |
| --- | --- |
| `ax.frame()` | `Scene3D` 내부에 마운트할 3D 축 눈금자와 눈금 표시. |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | 높이장 `z = f(x, y)` 또는 매개변수 곡면 `[x, y, z] = f(u, v)`(라이브 시그널에는 `parameter=`를 전달하고, 라이브 3D 시리즈는 `Scene3D` 내부나 `sig` 바인딩 안에 유지하세요). |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | 데이터 좌표 기반의 3D 곡선, 폴리라인 및 점군. |
| `ax.c2p([x, y, z])`, `ax.p2c(point)` | 3D 데이터 좌표와 월드 공간 길이 간 변환([3D 입체, 화살표 또는 `project3d` 레이블](../elements/scenes.md#3d-scenes-and-geometry) 배치에 사용). |

## 유동장과 유선

`ax.streamline(f, seed=..., dt=..., steps=..., stride=...)`는 하나의 시드
지점에서 3D 속도 콜백 `[vx, vy, vz] = f(x, y, z)`를 적분하며,
`ax.streamlines(f, seeds=...)`는 공통 스타일로 여러 경로를 한꺼번에
추적합니다. `point_on_path3d(curve, progress)`는 궤적을 따라 월드 포인트를
샘플링하고, `StreamlineFlash`는 경로를 따라 이동하는 펄스를 애니메이션합니다.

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

`ax.vector_field(f, samples=..., vector_scale=..., max_length=...)`은 동일한
3D 콜백을 규칙적인 격자에서 샘플링하고, 격자 간격에 가까워질수록 부드럽게
줄어드는 스케일된 방향 화살표를 그립니다.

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
