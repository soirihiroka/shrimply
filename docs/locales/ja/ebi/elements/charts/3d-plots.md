# 3D プロット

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

## 曲面と系列

| 使用する関数・要素 | 描画内容 |
| --- | --- |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | 高さ `z = f(x, y)`、または `f(u, v)` が返す点 `[x, y, z]` の曲面。 |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | 3D データ座標における曲線または点。 |
| `SurfaceGrid`, `Wireframe`, `Path3D`, `Scatter3D`, `Arrow3D` | `[20pt, 30pt, 0pt]` などのワールド座標におけるジオメトリ。 |

1 つの `Scene3D` 内にある系列はそのカメラを共有します。カメラ、`depth`、または系列リストはシグナルでアニメーションできます。頂点が動的に変化する曲面には `SurfaceGrid` を使用し、透視投影にするには `perspective=true` を設定します。また、3D の点に正立した 2D ラベルを追従させるには `project3d(point, camera, depth=depth)` を使用します。メッシュや立体については [Scene3D](../scene-3d.md) を参照してください。

`ax.c2p([x, y, z])` はデータ座標をワールド座標の長さへ変換し、`ax.p2c(point)` はその逆変換を行います。

## 流れ場と流線

`ax.streamline` はシード点から 3D ベクトル場のコールバックを積分し、`ax.streamlines(f, seeds=...)` は共通のスタイルで複数のパスをトレースします。`dt` は積分ステップ、`steps` はステップ数、`stride` はどのサンプルを曲線のアンカーにするかを制御します。`StreamlineFlash` は進行度 `0` から `1` に沿ってパス上のトレースをアニメーションさせ（`span=1` では消去する前にトレース全体を描画します）、`point_on_path3d` は曲線上のワールド座標位置をサンプリングします。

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

## ベクトル場

`ax.vector_field` は同じコールバックシグネチャを使ってグリッドをサンプリングし、流れの方向を示す矢印を描画します。矢印はグリッド間隔付近で滑らかに短くなります。矢印の長さを制御するには `max_length` または `vector_scale` を使用します。ワールド座標で個別の矢印を描画するには `Arrow3D(start, end)` を使用します。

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
