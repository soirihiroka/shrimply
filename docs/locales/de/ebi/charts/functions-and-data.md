# Funktionen und Daten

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

`read<List<T>>(path)` lädt CSV-, JSON- oder YAML-Datensätze aus einem relativen
Pfad oder einer URL. ([Datenquelle](https://vega.github.io/vega-datasets/datasets/seattle_weather/).)

## Achsen und 2D-Plots

| Konstrukt | Zeichnet |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Kartesische Achsen, Koordinatengitter, Polarhilfslinien oder komplexe Ebenen (`[real, imag]`). Rufe `.frame()` auf, wenn außerhalb von `Plot` eingehängt wird. |
| `NumberLine`, `UnitInterval` | Einzelne horizontale Achse. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`, `[x, y] = f(t)` oder polar `r = f(theta)` im Bogenmaß (`progress` und `span` in `0..1` zeichnen partielle parametrische/polare Kurven). |
| `ax.plot_implicit_curve(f, level=0)` | Implizite Kurve `f(x, y) = level`. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Polylinien, Streupunkte oder Balken aus `[x, y]`-Paaren. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Fläche bis zur Achse oder bis `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Ableitung, Integral ab der unteren Grenze oder Sekantensteigungsdreieck. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Koordinatenhilfslinien und Beschriftungen. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Vektor vom Ursprung, 2D-Pfeilfeld oder 2D-Stromlinien. |

- `ax.c2p([x, y])` und `ax.p2c([px, py])` rechnen zwischen Datenkoordinaten und Canvas-Punkten um.
- Setze `x_log_base` oder `y_log_base` für logarithmische Achsen (positive Bereiche) und `edge_axes=true` auf `Plot`, um Skalen am linken und unteren Rand zu platzieren.

## Verformbare Gitter und Pfade

`ax.deform_grid(f)` und `ax.deform_path(f, points=..., closed=true)` verformen
Gitterlinien oder Polylinien mittels `f([x, y]) -> [x2, y2]`, während `progress`
von `0` bis `1` läuft (erhöhe `samples=32` für engere Krümmungen):

```ebi-scene
../scenes/deform.ebi
```

## Mehrere Kurven vergleichen

`ax.plot_line_collection(lines, colors=..., y_offset=...)` zeichnet mehrere
`[x, y]`-Kurven mit optionalem vertikalem Versatz. `ax.scatter` akzeptiert
Listen mit `colors` und `radii` pro Punkt (oder einzelne Werte für `fill` und
`radius`):

```ebi-scene
../scenes/dense.ebi
```

## Daten animieren

Übergib Signale an `points`, `level`, `dx`, `x` oder `bandwidth` (Zählwerte wie
`bins` und `samples` bleiben ganzzahlig), oder binde
`sig ax = Axes(x_range=[-extent, extent])`, um Achsen und Datenreihen gemeinsam
zu zoomen. Bei abgetasteten Funktionen leitet `parameter=value` ein
nachgestelltes Live-`Number`-Argument an die Callback-Funktion weiter:

```ebi-scene
../scenes/live_contour.ebi
```
