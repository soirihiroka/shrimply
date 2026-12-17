# Funkcje i dane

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

`read<List<T>>(path)` wczytuje rekordy CSV, JSON lub YAML ze ścieżki względnej
lub adresu URL. ([Źródło zbioru danych](https://vega.github.io/vega-datasets/datasets/seattle_weather/).)

## Osie i wykresy 2D

| Konstrukcja | Rysuje |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Osie kartezjańskie, siatki współrzędnych, prowadnice biegunowe lub płaszczyzny zespolone (`[real, imag]`). Wywołaj `.frame()` przy osadzaniu poza `Plot`. |
| `NumberLine`, `UnitInterval` | Pojedynczą oś poziomą. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`, `[x, y] = f(t)` lub biegunowe `r = f(theta)` w radianach (`progress` i `span` z zakresu `0..1` rysują częściowe krzywe parametryczne/biegunowe). |
| `ax.plot_implicit_curve(f, level=0)` | Krzywą uwikłaną `f(x, y) = level`. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Łamane, punkty rozrzutu lub słupki z par `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Pole do osi lub do `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Pochodną, całkę od dolnej granicy lub trójkąt nachylenia siecznej. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Linie pomocnicze współrzędnych i etykiety. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Wektor z początku układu, pole strzałek 2D lub linie prądu 2D. |

- `ax.c2p([x, y])` i `ax.p2c([px, py])` przeliczają między współrzędnymi danych a punktami płótna.
- Ustaw `x_log_base` lub `y_log_base` dla osi logarytmicznych (zakresy dodatnie) oraz `edge_axes=true` na `Plot`, aby umieścić podziałki wzdłuż lewej i dolnej krawędzi.

## Deformowalne siatki i ścieżki

`ax.deform_grid(f)` oraz `ax.deform_path(f, points=..., closed=true)` odkształcają
linie siatki lub łamane za pomocą `f([x, y]) -> [x2, y2]` w miarę jak `progress`
zmienia się od `0` do `1` (zwiększ `samples=32` dla ostrzejszych zakrętów):

```ebi-scene
../scenes/deform.ebi
```

## Porównywanie wielu krzywych

`ax.plot_line_collection(lines, colors=..., y_offset=...)` rysuje wiele krzywych
`[x, y]` z opcjonalnym przesunięciem pionowym. `ax.scatter` przyjmuje listy
`colors` i `radii` dla poszczególnych punktów (lub pojedyncze `fill` i `radius`):

```ebi-scene
../scenes/dense.ebi
```

## Animowanie danych

Przekazuj sygnały do `points`, `level`, `dx`, `x` lub `bandwidth` (zachowując
liczniki takie jak `bins` i `samples` jako liczby całkowite) albo powiąż
`sig ax = Axes(x_range=[-extent, extent])`, aby wspólnie powiększać osie i
serie. Dla funkcji próbkowanych przekaż `parameter=value`, aby podawać żywy
końcowy argument `Number` do funkcji zwrotnej:

```ebi-scene
../scenes/live_contour.ebi
```
