# Funzioni e dati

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

`read<List<T>>(path)` carica record CSV, JSON o YAML da un percorso relativo o
da un URL. ([Fonte del dataset](https://vega.github.io/vega-datasets/datasets/seattle_weather/).)

## Assi e grafici 2D

| Costrutto | Disegna |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Assi cartesiani, griglie di coordinate, guide polari o piani complessi (`[real, imag]`). Chiama `.frame()` quando monti fuori da `Plot`. |
| `NumberLine`, `UnitInterval` | Singolo asse orizzontale. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`, `[x, y] = f(t)` o polare `r = f(theta)` in radianti (`progress` e `span` in `0..1` tracciano curve parametriche/polari parziali). |
| `ax.plot_implicit_curve(f, level=0)` | Curva implicita `f(x, y) = level`. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Polilinee, punti di dispersione o barre da coppie `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Area fino all'asse o fino a `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Derivata, integrale dall'estremo inferiore o triangolo di pendenza secante. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Guide di coordinate ed etichette. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Vettore dall'origine, campo di frecce 2D o linee di flusso 2D. |

- `ax.c2p([x, y])` e `ax.p2c([px, py])` convertono tra coordinate dei dati e punti della tela.
- Imposta `x_log_base` o `y_log_base` per assi logaritmici (intervalli positivi), e `edge_axes=true` su `Plot` per posizionare i righelli lungo i bordi sinistro e inferiore.

## Griglie e percorsi deformabili

`ax.deform_grid(f)` e `ax.deform_path(f, points=..., closed=true)` deformano
linee della griglia o polilinee tramite `f([x, y]) -> [x2, y2]` mentre `progress`
va da `0` a `1` (aumenta `samples=32` per curve più strette):

```ebi-scene
../scenes/deform.ebi
```

## Confrontare più tracce

`ax.plot_line_collection(lines, colors=..., y_offset=...)` disegna più tracce
`[x, y]` con separazione verticale opzionale. `ax.scatter` accetta elenchi
`colors` e `radii` per punto (oppure un singolo `fill` e `radius`):

```ebi-scene
../scenes/dense.ebi
```

## Animare i dati

Passa segnali a `points`, `level`, `dx`, `x` o `bandwidth` (mantenendo interi i
conteggi come `bins` e `samples`), oppure lega
`sig ax = Axes(x_range=[-extent, extent])` per eseguire lo zoom di assi e serie
insieme. Per le funzioni campionate, passa `parameter=value` per inoltrare un
argomento finale `Number` live alla callback:

```ebi-scene
../scenes/live_contour.ebi
```
