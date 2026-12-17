# 3B Grafikler

Bir [`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry) içindeki
`ThreeDAxes` üzerinde 3B eğriler, yüzeyler, akım çizgileri ve vektör alanları
çizin. `depth` değerini `0`'dan `1`'e canlandırmak, üstten düz bir grafikten tam
3B projeksiyona yumuşak bir geçiş sağlar:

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

## Yüzeyler ve 3B seriler

| Yöntem | Ne çizer |
| --- | --- |
| `ax.frame()` | `Scene3D` içine yerleştirmek için 3B eksen cetvelleri ve işaretleri. |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | Yükseklik alanı `z = f(x, y)` veya parametrik yüzey `[x, y, z] = f(u, v)` (canlı sinyaller için `parameter=` geçin ve canlı 3B serileri `Scene3D` veya bir `sig` bağlaması içinde tutun). |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | Veri koordinatlarında 3B eğriler, çoklu çizgiler ve nokta bulutları. |
| `ax.c2p([x, y, z])`, `ax.p2c(point)` | 3B veri koordinatları ile dünya uzayı uzunlukları arasında dönüşüm yapar ([3B cisimler, oklar veya `project3d` etiketleri](../elements/scenes.md#3d-scenes-and-geometry) yerleştirmek için). |

## Akış alanları ve akım çizgileri

`ax.streamline(f, seed=..., dt=..., steps=..., stride=...)`, tek bir başlangıç
noktasından 3B hız geri çağırmasını `[vx, vy, vz] = f(x, y, z)` entegre eder;
`ax.streamlines(f, seeds=...)` ise ortak stille bir grubu izler.
`point_on_path3d(curve, progress)` yörünge boyunca bir dünya noktası örnekler ve
`StreamlineFlash` bu yol boyunca ilerleyen bir darbeyi canlandırır:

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

## Vektör alanları

`ax.vector_field(f, samples=..., vector_scale=..., max_length=...)`, aynı 3B
geri çağırmayı düzenli bir kafes üzerinde örnekler ve ızgara aralığına yaklaştıkça
yumuşakça incelen ölçeklenmiş yön okları çizer:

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
