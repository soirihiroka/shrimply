# Fonksiyonlar ve Veriler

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

`read<List<T>>(path)`, göreli bir yoldan veya URL'den CSV, JSON ya da YAML
kayıtlarını yükler. ([Veri kümesi kaynağı](https://vega.github.io/vega-datasets/datasets/seattle_weather/).)

## Eksenler ve 2B grafikler

| Yapı | Ne çizer |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Kartezyen eksenler, koordinat ızgaraları, kutupsal kılavuzlar veya karmaşık düzlemler (`[real, imag]`). `Plot` dışında yerleştirirken `.frame()` çağırın. |
| `NumberLine`, `UnitInterval` | Tek yatay eksen. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`, `[x, y] = f(t)` veya radyan cinsinden kutupsal `r = f(theta)` (`0..1` aralığındaki `progress` ve `span`, kısmi parametrik/kutupsal eğriler çizer). |
| `ax.plot_implicit_curve(f, level=0)` | Kapalı eğri `f(x, y) = level`. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | `[x, y]` çiftlerinden çoklu çizgiler, saçılım noktaları veya çubuklar. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Eksene veya `bounded_function`'a kadar olan alan. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Türev, alt sınırdan integral veya kesen eğim üçgeni. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Koordinat kılavuzları ve etiketler. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Orijinden vektör, 2B ok alanı veya 2B akım çizgileri. |

- `ax.c2p([x, y])` ve `ax.p2c([px, py])` veri koordinatları ile tuval noktaları arasında dönüşüm yapar.
- Logaritmik eksenler (pozitif aralıklar) için `x_log_base` veya `y_log_base`, cetvelleri sol ve alt kenarlara yerleştirmek için `Plot` üzerinde `edge_axes=true` ayarlayın.

## Deforme edilebilir ızgaralar ve yollar

`ax.deform_grid(f)` ve `ax.deform_path(f, points=..., closed=true)`, `progress`
değeri `0`'dan `1`'e giderken ızgara çizgilerini veya çoklu çizgileri
`f([x, y]) -> [x2, y2]` ile büker (daha keskin kıvrımlar için `samples=32`
değerini artırın):

```ebi-scene
../scenes/deform.ebi
```

## Birden fazla izi karşılaştırma

`ax.plot_line_collection(lines, colors=..., y_offset=...)`, isteğe bağlı dikey
ayırmayla birden fazla `[x, y]` izi çizer. `ax.scatter`, nokta başına `colors`
ve `radii` listelerini (veya tek bir `fill` ve `radius` değerini) kabul eder:

```ebi-scene
../scenes/dense.ebi
```

## Verileri canlandırma

`points`, `level`, `dx`, `x` veya `bandwidth` parametrelerine sinyaller geçin
(`bins` ve `samples` gibi sayımları tam sayı tutarak) veya eksenleri ve serileri
birlikte yakınlaştırmak için `sig ax = Axes(x_range=[-extent, extent])`
bağlayın. Örneklenen fonksiyonlarda geri çağırmaya canlı bir sondaki `Number`
argümanı iletmek için `parameter=value` geçin:

```ebi-scene
../scenes/live_contour.ebi
```
