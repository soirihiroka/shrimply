# 3B Grafikler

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

## Yüzeyler ve seriler

| Kullanım | Çizilecek öğe |
| --- | --- |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | Bir `z = f(x, y)` yüksekliği veya `f(u, v)` tarafından döndürülen `[x, y, z]` noktaları. |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | 3B veri koordinatlarında bir eğri veya noktalar. |
| `SurfaceGrid`, `Wireframe`, `Path3D`, `Scatter3D`, `Arrow3D` | `[20pt, 30pt, 0pt]` gibi dünya koordinatlarında geometri. |

Tek bir `Scene3D` içindeki seriler aynı kamerayı paylaşır. Kamerayı, `depth`
değerini veya seri listesini sinyallerle canlandırın. Canlı köşelere sahip bir
yüzey için `SurfaceGrid` kullanın, perspektif izdüşüm için `perspective=true`
ayarlayın ve bir 3B noktaya bağlı dik bir 2B etiketi korumak için
`project3d(point, camera, depth=depth)` kullanın. Örgüler ve katı cisimler
için [Scene3D](../scene-3d.md) sayfasına bakın.

`ax.c2p([x, y, z])` veri koordinatlarını dünya uzunluklarına dönüştürür ve
`ax.p2c(point)` geri dönüştürür.

## Akış alanları ve akım çizgileri

`ax.streamline` bir tohum noktasından başlayarak 3B vektör alanı geri çağrımını
entegre eder; `ax.streamlines(f, seeds=...)` ise ortak stille birden fazla yol
izler. `dt` entegrasyon adımını, `steps` adım sayısını belirler ve `stride`
hangi örneklerin eğri dayanak noktası olacağını denetler. `StreamlineFlash`
bir yol boyunca izi `0`'dan `1`'e ilerlemeyle canlandırır (`span=1` silmeden
önce tüm izi çizer) ve `point_on_path3d` eğri boyunca bir dünya konumu örnekler.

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

`ax.vector_field` bir ızgarayı örneklemek ve akış yönünü gösteren oklar çizmek
için aynı geri çağrım imzasını kullanır. Oklar ızgara aralığına yaklaştıkça
yumuşak bir şekilde kısalır; ok uzunluklarını denetlemek için `max_length` veya
`vector_scale` kullanın. Dünya koordinatlarında tek bir ok için
`Arrow3D(start, end)` kullanın.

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
