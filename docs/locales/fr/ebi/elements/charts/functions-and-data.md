# Fonctions et données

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

Les observations apparaissent en fondu une année à la fois. Chaque point associe la température minimale et maximale quotidienne issue de l’une des 1 461 observations météorologiques de Seattle entre 2012 et 2015. [Données de la NOAA via Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

`read<List<WeatherDay>>` accepte un chemin relatif au projet ou une URL HTTP(S).
Ebi utilise l’extension du chemin de l’URL pour sélectionner le format de données. Un cache
en mémoire borné réutilise les téléchargements lors des rechargements à chaud. Le redémarrage de la session
les récupère à nouveau.
Dans un navigateur, le serveur doit autoriser les requêtes multiorigines lorsqu’il se trouve sur une
origine différente.

| Utiliser | Pour tracer |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Des axes cartésiens, une grille rectangulaire, des repères polaires ou un plan complexe. Appelez `frame()` pour l’afficher. |
| `NumberLine`, `UnitInterval` | Un axe horizontal unique étiqueté. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | Une fonction, une fonction retournant `[x, y]` ou un rayon en fonction d’un angle en radians. |
| `ax.plot_implicit_curve(f)` | Une courbe de niveau telle que `x*x + y*y - 1 = 0`, avec `level=0` par défaut. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Une ligne, des marqueurs ou des barres. Chaque paire de coordonnées est `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | L’aire jusqu’à l’axe ou jusqu’à `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Une dérivée, une intégrale à partir de la borne inférieure de l’intervalle ou une sécante avec variation verticale et horizontale. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Des repères et des annotations. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Une flèche depuis l’origine, des flèches échantillonnées à partir d’un champ de vecteurs ou des trajectoires à travers ce champ. |

Utilisez `ax.c2p([x, y])` pour positionner un élément Ebi à partir de données. Utilisez
`ax.p2c([x, y])` pour l’opération inverse. Pour un axe logarithmique, définissez
`x_log_base` ou `y_log_base` et utilisez des bornes d’intervalle positives. Sur un plan
complexe, passez `[real, imaginary]`.

Définissez `edge_axes=true` sur `Plot` pour placer les règles et les étiquettes de graduation le long des
bords gauche et inférieur. La grille est dessinée derrière les séries.

Passez un signal à `points` sur `ax.plot_line_graph` ou `ax.scatter` pour déplacer les données. Pour un tracé de fonction, passez un second `Number` dans la fonction de rappel avec `parameter=` comme dans l’[exemple d’onde](../charts.md). Les courbes échantillonnées et les contours conservent les points calculés lors de la construction. Vous pouvez animer la position, la rotation, l’échelle ou l’opacité de l’élément obtenu.
