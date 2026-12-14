# Graphiques

Commencez avec `Axes()` pour un graphe ou `NumberPlane()` pour une grille. Les mêmes
coordonnées permettent de placer des courbes, des marqueurs, des repères et des étiquettes. Ces éléments visuels sont
des éléments Ebi que vous pouvez placer et animer.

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

Modifiez **Amplitude** pour voir la courbe et le marqueur se déplacer ensemble. Ils tirent
leurs coordonnées du même signal. Déplacer
le `Plot` déplace ses axes et tous ses enfants ensemble. Chaque série peut
également être montée et animée comme un élément indépendant. Un graphique utilise la
plage de l’axe des x, sauf si vous lui donnez un `x_range` distinct. Pour les axes, une troisième valeur de plage
indique le pas des graduations. Dans la plage d’échantillonnage d’un graphique, elle contrôle le pas
d’échantillonnage. Les longueurs Ebi telles que `320pt` définissent `x_length` et `y_length`.

## Guides des graphiques

- <span id="plot-functions-data-and-annotations"></span>[Fonctions et données](charts/functions-and-data.md) couvre les axes, les courbes, les points et les annotations.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Distributions](charts/distributions.md) couvre les histogrammes, les estimations de densité et les graphiques statistiques.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[Graphiques 3D](charts/3d-plots.md) couvre les trajectoires 3D, les surfaces, les champs d’écoulement et les champs de vecteurs.
