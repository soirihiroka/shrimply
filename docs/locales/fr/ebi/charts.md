# Graphiques

Construisez des systèmes de coordonnées avec `Axes()` ou `NumberPlane()`, puis
montez des courbes, nuages de points, distributions, cartes de chaleur ou
surfaces 3D en tant qu’éléments Ebi.

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
let amplitude = reflect(1)
fn wave(x: Number, phase: Number): Number {
    return amplitude * sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
animate(phase, to=TAU, duration=3s, ease="linear")
```

Dans les plages `[min, max, step]`, `step` définit l’espacement des graduations
sur les axes et le pas d’échantillonnage des fonctions tracées. `x_length` et
`y_length` acceptent des longueurs telles que `320pt`.

## Échelles partagées, catégories et dates

Partagez des instances `LinearScale`, `CategoryScale` ou `DateTimeScale` entre
plusieurs panneaux afin d’aligner les valeurs, à l’aide de `Grid(spans=...)` et
d’un `Axis` partagé :

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)` convertit les chaînes de catégories ou
  d’horodatages en coordonnées numériques ; `scale_value(scale, value)` associe
  les valeurs de données à des positions en points.
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` centre les
  catégories dans des bandes égales à partir de `0`.
- `DateTimeScale` accepte les dates `YYYY-MM-DD` ou les horodatages RFC 3339 en
  UTC ; formatez les graduations sur `Axis` avec `format="%Y-%m-%d"` ou
  `"%H:%M:%S%.3f"`.

## Cartes de chaleur et courbes de niveau

`Heatmap`, `ContourPlot`, `Histogram2D` et `Hexbin` projettent des données 2D
via une `ColorScale` (`palette` : `"viridis"`, `"plasma"`, `"inferno"`,
`"magma"`, `"turbo"`, `"coolwarm"` ou `"gray"` ; `normalization` : `"linear"` ou
`"log"`) et une `ColorBar` optionnelle (`color_value(scale, value)` échantillonne
directement une couleur) :

```ebi-scene
scenes/heatmap.ebi
```

| Graphique | Données d’entrée |
| --- | --- |
| `Heatmap` | Matrice rectangulaire de lignes numériques (une valeur par cellule). |
| `ContourPlot` | Grille d’échantillons 2×2+ avec des `levels` croissants (`filled=true` colore les bandes). |
| `Histogram2D` | Enregistrements `{x, y}` regroupés selon `bins=[columns, rows]`. |
| `Hexbin` | Enregistrements `{x, y}` regroupés sur deux grilles hexagonales décalées. |

## Guides des graphiques

- <span id="plot-functions-data-and-annotations"></span>[Fonctions et données](charts/functions-and-data.md) : axes 2D, courbes, grilles déformables, tracés multiples et signaux dynamiques.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Distributions et séries](charts/distributions.md) : histogrammes, estimations de densité, boîtes à moustaches/violons et graphiques multi-séries.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[Graphiques 3D et champs](charts/3d-plots.md) : `ThreeDAxes`, surfaces, lignes de courant et champs de vecteurs.
