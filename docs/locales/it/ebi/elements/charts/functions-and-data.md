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

Le osservazioni appaiono in dissolvenza un anno alla volta. Ogni punto abbina la temperatura minima e massima giornaliera di una delle 1.461 osservazioni meteorologiche di Seattle tra il 2012 e il 2015. [Dati NOAA tramite Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

`read<List<WeatherDay>>` accetta un percorso relativo al progetto o un URL HTTP(S). Ebi usa l’estensione del percorso dell’URL per selezionare il formato dei dati. Una cache in memoria limitata riutilizza i download tra i ricaricamenti a caldo. Riavviando la sessione i dati vengono recuperati nuovamente.
In un browser, il server deve consentire le richieste cross-origin quando si trova su un’origine diversa.

| Usa | Per disegnare |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Assi cartesiani, una griglia rettangolare, guide polari o un piano complesso. Chiama `frame()` per mostrarlo. |
| `NumberLine`, `UnitInterval` | Un singolo asse orizzontale con etichette. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | Una funzione, una funzione che restituisce `[x, y]` oppure un raggio in funzione dell’angolo in radianti. |
| `ax.plot_implicit_curve(f)` | Un insieme di livello come `x*x + y*y - 1 = 0`, con `level=0` come valore predefinito. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Una linea, indicatori o barre. Ogni coppia di coordinate è `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | L’area fino all’asse o fino a `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Una derivata, un integrale dall’estremo inferiore dell’intervallo o una secante con incremento verticale e orizzontale. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Guide e annotazioni. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Una freccia dall’origine, frecce campionate da un campo vettoriale o traiettorie attraverso quel campo. |

Usa `ax.c2p([x, y])` per posizionare un elemento Ebi a partire dai dati. Usa `ax.p2c([x, y])` per l’operazione inversa. Per un asse logaritmico, imposta `x_log_base` o `y_log_base` e usa estremi dell’intervallo positivi. Su un piano complesso, passa `[real, imaginary]`.

Imposta `edge_axes=true` su `Plot` per posizionare i righelli e le etichette delle tacche lungo i bordi sinistro e inferiore. La griglia viene disegnata dietro alle serie.

Passa un segnale a `points` su `ax.plot_line_graph` o `ax.scatter` per spostare i dati. Per il grafico di una funzione, passa un secondo `Number` nella callback con `parameter=` come nell’[esempio dell’onda](../charts.md). Le curve campionate e le curve di livello mantengono i punti calcolati alla creazione. Puoi animare la posizione, la rotazione, la scala o l’opacità dell’elemento risultante.
