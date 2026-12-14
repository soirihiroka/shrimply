# 3D 圖表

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

## 曲面與數列

| 使用 | 來繪製 |
| --- | --- |
| `ax.plot_surface(f)`、`ax.plot_parametric_surface(f)` | 高度 `z = f(x, y)`，或由 `f(u, v)` 回傳的 `[x, y, z]` 座標點。 |
| `ax.plot_parametric_curve(f)`、`ax.plot_line_graph(points)`、`ax.scatter(points)` | 3D 資料座標中的曲線或資料點。 |
| `SurfaceGrid`、`Wireframe`、`Path3D`、`Scatter3D`、`Arrow3D` | 世界座標中的幾何圖形，例如 `[20pt, 30pt, 0pt]`。 |

同一個 `Scene3D` 內的數列會共用其攝影機。可透過訊號為攝影機、`depth` 或數列清單製作動畫。使用 `SurfaceGrid` 可建立具有即時頂點的曲面，設定 `perspective=true` 可啟用透視投影，並使用 `project3d(point, camera, depth=depth)` 讓直立的 2D 標籤固定附著在 3D 點上。如需網格與立體圖形的說明，請參閱 [Scene3D](../scene-3d.md)。

`ax.c2p([x, y, z])` 可將資料座標轉換為世界座標長度，而 `ax.p2c(point)` 則可反向轉換。

## 流場與流線

`ax.streamline` 會從一個種子點開始積分 3D 向量場回呼函式，而 `ax.streamlines(f, seeds=...)` 則會以共用樣式追蹤多條路徑。`dt` 設定積分步長，`steps` 設定步數，`stride` 控制哪些取樣點會成為曲線錨點。`StreamlineFlash` 會沿著路徑從進度 `0` 到 `1` 為軌跡製作動畫（`span=1` 會在擦除前繪製出完整軌跡），而 `point_on_path3d` 則會沿曲線取樣世界座標位置。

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

## 向量場

`ax.vector_field` 使用相同的回呼函式簽章來取樣網格，並繪製顯示流向的箭頭。箭頭在接近網格間距時會平滑縮短；可使用 `max_length` 或 `vector_scale` 來控制箭頭長度。若要在世界座標中繪製單一箭頭，請使用 `Arrow3D(start, end)`。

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
