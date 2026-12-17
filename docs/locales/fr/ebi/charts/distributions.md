# Distributions

```ebi-demo-open
type WeatherDay = {
    date: String, precipitation: Number, temp_max: Number,
    temp_min: Number, wind: Number, weather: String
}
let url = "https://raw.githubusercontent.com/vega/vega/main/docs/data/seattle-weather.csv"
let days = read<List<WeatherDay>>(url)
let highs = days.map(fn (day: WeatherDay): Number { return day.temp_max })
let bins = reflect(18)
let bandwidth = reflect(2)
let xs = LinearScale(domain=[-5, 40], range=[-180pt, 180pt])
let ys = LinearScale(domain=[0, 0.08], range=[80pt, -80pt])
let bars = <Histogram values={highs} bins={bins} normalization="density" x_scale={xs} y_scale={ys} fill="blue4"/>
let estimate = <DensityPlot values={highs} bandwidth={bandwidth} x_scale={xs} y_scale={ys} fill="orange3" shade={false}/>
let ax = NumberPlane(x_range=[-5, 40, 5], y_range=[0, 0.08, 0.02], x_length=360pt, y_length=160pt)
<Plot axes={ax} edge_axes={true} font_size={10pt}>
    {bars}
    {estimate}
</Plot>
<Text text="Density" position={[-180pt, -98pt]} font_size={12pt}/>
<Text text="Daily high (°C)" position={[0pt, 104pt]} font_size={12pt}/>
estimate.create(duration=1s)
wait(500ms)
estimate.uncreate(duration=1s)
```

[Source du jeu de données](https://vega.github.io/vega-datasets/datasets/seattle_weather/).

## Choisir un graphique statistique

`LinearScale` associe un `domain` de données (ou `DataRange(values)`) à une
plage `range` en points.

| Élément | Affiche |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Effectifs/densité par classes, densité par noyau, courbe normale ou fonction de répartition empirique. |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | Quartiles ou densité en miroir (`width`, `bandwidth`, `vertical=false`). |
| `Scatter`, `LinePlot`, `StemPlot` | Points, lignes reliées (`interpolation="step" | "step_before" | "step_mid"`) ou tiges. |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | Aire jusqu’à la ligne de base, bande `[low, high]` ou barres d’erreur `{x, low, high}` (`cap_size=0pt` masque les extrémités). |
| `BarChart`, `StackedAreaPlot`, `PieChart` | Barres catégorielles, séries empilées et diagrammes circulaires ou en anneau (`0 < inner_radius < radius`). |
| `Axis`, `Grid`, `Legend` | Règles autonomes, lignes de grille et légendes. |

## Comparer des séries associées

```ebi-scene
../scenes/series.ebi
```

- `BarChart` accepte une liste ou une matrice de lignes de séries (`stacked=true`
  empile séparément les valeurs positives et négatives ; `horizontal=true`
  utilise `x_range`).
- `StackedAreaPlot` empile des lignes non négatives sur une liste `x` croissante
  partagée.
- `PieChart` affiche des parts non négatives ; définissez `inner_radius` pour un
  diagramme en anneau.
