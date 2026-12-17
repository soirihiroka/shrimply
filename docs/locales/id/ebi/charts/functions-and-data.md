# Fungsi dan Data

```ebi-demo-open
type WeatherDay = {
    date: String, precipitation: Number, temp_max: Number,
    temp_min: Number, wind: Number, weather: String
}
let url = "https://raw.githubusercontent.com/vega/vega/main/docs/data/seattle-weather.csv"
let days = read<List<WeatherDay>>(url)
let ax = NumberPlane(x_range=[-10, 20, 5], y_range=[-5, 40, 5], x_length=330pt, y_length=200pt)
let dates = days.map(fn (day: WeatherDay): String { return day.date })
let points = days.map(fn (day: WeatherDay): List<Number, 2> {
    return [day.temp_min, day.temp_max]
})
let years = [2012, 2013, 2014, 2015].map(fn (year: Number): Element {
    let start = dates.bisect_left("{year}-01-01")
    let end = dates.bisect_left("{year + 1}-01-01")
    return ax.scatter(points.slice(start=start, end=end), radius=1.5pt, fill=Color("blue2"))
})
<Plot axes={ax} edge_axes={true}/>
<Text text="Daily high (°C)" position={[-165pt, -116pt]} font_size={12pt}/>
<Text text="Daily low (°C)" position={[0pt, 125pt]} font_size={12pt}/>
for observations in years {
    observations.fade_in(duration=500ms)
}
wait(1200ms)
years.fade_out(duration=500ms)
```

`read<List<T>>(path)` memuat rekaman CSV, JSON, atau YAML dari jalur relatif
atau URL. ([Sumber himpunan data](https://vega.github.io/vega-datasets/datasets/seattle_weather/).)

## Sumbu dan plot 2D

| Konstruksi | Menggambar |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Sumbu Kartesius, kisi koordinat, panduan polar, atau bidang kompleks (`[real, imag]`). Panggil `.frame()` saat memasang di luar `Plot`. |
| `NumberLine`, `UnitInterval` | Satu sumbu horizontal. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`, `[x, y] = f(t)`, atau polar `r = f(theta)` dalam radian (`progress` dan `span` dalam `0..1` menggambar sebagian kurva parametrik/polar). |
| `ax.plot_implicit_curve(f, level=0)` | Kurva implisit `f(x, y) = level`. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Poliline, titik sebar, atau batang dari pasangan `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Area hingga sumbu atau hingga `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Turunan, integral dari batas bawah, atau segitiga kemiringan sekan. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Panduan koordinat dan label. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Vektor dari titik asal, medan panah 2D, atau garis arus 2D. |

- `ax.c2p([x, y])` dan `ax.p2c([px, py])` mengonversi antara koordinat data dan titik kanvas.
- Atur `x_log_base` atau `y_log_base` untuk sumbu logaritmik (rentang positif), dan `edge_axes=true` pada `Plot` untuk menempatkan penggaris di sepanjang tepi kiri dan bawah.

## Kisi dan jalur yang dapat dideformasi

`ax.deform_grid(f)` dan `ax.deform_path(f, points=..., closed=true)` melengkungkan
garis kisi atau poliline menurut `f([x, y]) -> [x2, y2]` saat `progress` bergerak
dari `0` ke `1` (tingkatkan `samples=32` untuk lengkungan yang lebih tajam):

```ebi-scene
../scenes/deform.ebi
```

## Bandingkan beberapa jejak

`ax.plot_line_collection(lines, colors=..., y_offset=...)` menggambar beberapa
jejak `[x, y]` dengan pemisahan vertikal opsional. `ax.scatter` menerima daftar
`colors` dan `radii` per titik (atau satu nilai `fill` dan `radius`):

```ebi-scene
../scenes/dense.ebi
```

## Animasikan data

Teruskan sinyal ke `points`, `level`, `dx`, `x`, atau `bandwidth` (dengan menjaga
hitungan seperti `bins` dan `samples` tetap berupa bilangan bulat), atau ikat
`sig ax = Axes(x_range=[-extent, extent])` untuk memperbesar sumbu dan seri
secara bersamaan. Untuk fungsi tersampel, teruskan `parameter=value` untuk
meneruskan argumen akhir `Number` langsung ke fungsi balik:

```ebi-scene
../scenes/live_contour.ebi
```
