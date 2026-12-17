# Plot 3D

Gambar kurva 3D, permukaan, garis arus, dan medan vektor pada `ThreeDAxes` di
dalam [`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry). Menganimasikan
`depth` dari `0` ke `1` menghasilkan transisi mulus antara grafik datar tampak
atas dan proyeksi 3D penuh:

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

## Permukaan dan seri 3D

| Metode | Menggambar |
| --- | --- |
| `ax.frame()` | Penggaris sumbu 3D dan tanda skala untuk dipasang di dalam `Scene3D`. |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | Medan ketinggian `z = f(x, y)` atau permukaan parametrik `[x, y, z] = f(u, v)` (teruskan `parameter=` untuk sinyal langsung, dan simpan seri 3D langsung di dalam `Scene3D` atau pengikatan `sig`). |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | Kurva 3D, poliline, dan awan titik dalam koordinat data. |
| `ax.c2p([x, y, z])`, `ax.p2c(point)` | Mengonversi antara koordinat data 3D dan panjang ruang dunia (untuk menempatkan [benda padat 3D, panah, atau label `project3d`](../elements/scenes.md#3d-scenes-and-geometry)). |

## Medan aliran dan garis arus

`ax.streamline(f, seed=..., dt=..., steps=..., stride=...)` mengintegrasikan
fungsi balik kecepatan 3D `[vx, vy, vz] = f(x, y, z)` dari satu titik awal,
sedangkan `ax.streamlines(f, seeds=...)` menelusuri sekelompok titik dengan gaya
bersama. `point_on_path3d(curve, progress)` mengambil sampel titik ruang dunia
di sepanjang lintasan, dan `StreamlineFlash` menganimasikan pulsa bergerak di
sepanjangnya:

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

## Medan vektor

`ax.vector_field(f, samples=..., vector_scale=..., max_length=...)` mengambil
sampel fungsi balik 3D yang sama pada kisi teratur dan menggambar panah arah
berskala yang meruncing halus mendekati jarak kisi:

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
