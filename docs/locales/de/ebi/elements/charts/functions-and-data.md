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

Die Messwerte werden jahrweise eingeblendet. Jeder Punkt kombiniert das Tagesminimum
und -maximum aus einer der 1.461 Wetterbeobachtungen von Seattle zwischen 2012 und
2015. [NOAA-Daten über Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

`read<List<WeatherDay>>` akzeptiert einen projektrelativen Pfad oder eine HTTP(S)-URL.
Ebi wählt das Datenformat anhand der Pfadendung der URL aus. Ein begrenzter
In-Memory-Cache verwendet Downloads bei Hot-Reloads wieder. Ein Neustart der Sitzung
lädt sie erneut herunter.
Im Browser muss der Server Cross-Origin-Abrufe erlauben, wenn er auf einem
anderen Origin liegt.

| Verwende | Zeichnet |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Kartesische Achsen, ein rechteckiges Gitter, Polarhilfslinien oder eine komplexe Ebene. Rufe `frame()` auf, um es anzuzeigen. |
| `NumberLine`, `UnitInterval` | Eine einzelne beschriftete horizontale Achse. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | Eine Funktion, eine Funktion, die `[x, y]` zurückgibt, oder einen Radius als Funktion des Winkels im Bogenmaß. |
| `ax.plot_implicit_curve(f)` | Eine Niveaumenge wie `x*x + y*y - 1 = 0`, standardmäßig mit `level=0`. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Eine Linie, Marker oder Balken. Jedes Koordinatenpaar ist `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Fläche bis zur Achse oder bis zu `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Eine Ableitung, ein Integral ab dem unteren Bereichsende oder eine Sekante mit Steigungs- und Laufabschnitt. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Hilfslinien und Beschriftungen. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Einen Pfeil vom Ursprung, Pfeile aus einem Vektorfeld oder Trajektorien durch dieses Feld. |

Verwende `ax.c2p([x, y])`, um ein Ebi-Element anhand von Daten zu positionieren. Verwende
`ax.p2c([x, y])` für die Umkehrung. Setze für eine logarithmische Achse
`x_log_base` oder `y_log_base` und verwende positive Bereichsenden. Übergib auf einer
komplexen Ebene `[real, imaginary]`.

Setze `edge_axes=true` auf `Plot`, um die Skalen und Teilstrichbeschriftungen am
linken und unteren Rand zu platzieren. Das Gitter wird hinter den Datenreihen gezeichnet.

Übergib ein Signal an `points` bei `ax.plot_line_graph` oder `ax.scatter`, um die Daten zu bewegen. Für einen Funktionsgraphen übergibst du ein zweites `Number` mit `parameter=` an den Callback, wie im [Wellenbeispiel](../charts.md). Abgetastete Kurven und Konturen behalten die bei der Erstellung berechneten Punkte bei. Du kannst Position, Rotation, Skalierung oder Deckkraft des resultierenden Elements animieren.
