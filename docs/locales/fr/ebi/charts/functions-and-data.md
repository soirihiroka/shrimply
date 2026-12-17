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

`read<List<T>>(path)` charge des enregistrements CSV, JSON ou YAML depuis un
chemin relatif ou une URL. ([Source du jeu de données](https://vega.github.io/vega-datasets/datasets/seattle_weather/).)

## Axes et graphiques 2D

| Élément | Dessine |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Axes cartésiens, grilles de coordonnées, repères polaires ou plans complexes (`[real, imag]`). Appelez `.frame()` lors d’un montage hors de `Plot`. |
| `NumberLine`, `UnitInterval` | Axe horizontal unique. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`, `[x, y] = f(t)` ou polaire `r = f(theta)` en radians (`progress` et `span` dans `0..1` tracent des courbes paramétriques/polaires partielles). |
| `ax.plot_implicit_curve(f, level=0)` | Courbe implicite `f(x, y) = level`. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Polylignes, nuages de points ou barres à partir de paires `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Aire jusqu’à l’axe ou jusqu’à `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Dérivée, primitive à partir de la borne inférieure ou triangle de pente sécante. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Repères de coordonnées et étiquettes. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Vecteur depuis l’origine, champ de flèches 2D ou lignes de courant 2D. |

- `ax.c2p([x, y])` et `ax.p2c([px, py])` convertissent entre les coordonnées de données et les points du canevas.
- Définissez `x_log_base` ou `y_log_base` pour des axes logarithmiques (plages positives), et `edge_axes=true` sur `Plot` pour placer les règles le long des bords gauche et inférieur.

## Grilles et chemins déformables

`ax.deform_grid(f)` et `ax.deform_path(f, points=..., closed=true)` déforment les
lignes de grille ou les polylignes par `f([x, y]) -> [x2, y2]` lorsque `progress`
passe de `0` à `1` (augmentez `samples=32` pour les courbures serrées) :

```ebi-scene
../scenes/deform.ebi
```

## Comparer plusieurs tracés

`ax.plot_line_collection(lines, colors=..., y_offset=...)` dessine plusieurs
tracés `[x, y]` avec un décalage vertical optionnel. `ax.scatter` accepte des
listes `colors` et `radii` par point (ou une valeur unique pour `fill` et
`radius`) :

```ebi-scene
../scenes/dense.ebi
```

## Animer les données

Passez des signaux à `points`, `level`, `dx`, `x` ou `bandwidth` (en gardant
entiers les compteurs tels que `bins` et `samples`), ou liez
`sig ax = Axes(x_range=[-extent, extent])` pour zoomer ensemble sur les axes et
les séries. Pour les fonctions échantillonnées, passez `parameter=value` afin de
transmettre un argument final `Number` dynamique au rappel :

```ebi-scene
../scenes/live_contour.ebi
```
