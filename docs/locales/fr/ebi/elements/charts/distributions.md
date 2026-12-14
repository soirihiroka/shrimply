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

Les barres regroupent les 1 461 températures maximales quotidiennes de Seattle de 2012 à
2015. Ajustez **Classes** pour modifier les groupes ou **Largeur de bande** pour changer la manière
dont la courbe de densité orange lisse les observations. [Données NOAA via Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

## Choisir un graphique

| Utiliser | Pour afficher |
| --- | --- |
| `Scatter`, `LinePlot` | Des points individuels ou une série reliée. |
| `AreaPlot`, `BandPlot` | L’aire sous une série ou entre ses valeurs `low` et `high`. |
| `BoxPlot`, `BoxSummary(values)` | Une distribution résumée par quartiles. |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Des classes, une estimation lissée, un modèle normal ou des observations cumulées. |
| `Axis`, `Grid`, `Legend` | Des graduations, des lignes de grille et des légendes. |

`LinearScale` associe un `domain` de données à une plage de coordonnées `range`. Utilisez `DataRange(values)` pour obtenir un domaine à partir des données. Passez des listes directement, ou transformez des enregistrements avec [DataFrames et SQL](../../types/dataframes-and-sql.md) et appelez `.to_list()`.
