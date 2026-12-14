# Graphiques 3D

```ebi-demo-open
let ax = ThreeDAxes(x_range=[-3, 3, 1], y_range=[-3, 3, 1], z_range=[-2, 2, 1])
fn trajectory(t: Number): List<Number, 3> {
    return [t, 2 * sin(t), 1.5 * cos(2 * t)]
}
let trace = ax.plot_parametric_curve(trajectory, t_range=[-3, 3])
mut heading = -90deg
mut elevation = 90deg
mut depth = 0
sig camera = Camera3D(azimuth=heading, elevation=elevation)
<Scene3D camera={camera} depth={depth}>
    {ax.frame()}
    {trace}
</Scene3D>
<Animation flow="sequence">
    {wait(400ms)}
    <Animation flow="parallel">
        {animate(elevation, to=28deg, duration=1.8s, ease="smootherstep")}
        {animate(heading, to=-45deg, duration=1.8s, ease="smootherstep")}
        {animate(depth, to=1, duration=1.8s, ease="smootherstep")}
    </Animation>
    {animate(heading, to=180deg, duration=3s, ease="smootherstep")}
    <Animation flow="parallel">
        {animate(elevation, to=90deg, duration=2s, ease="smootherstep")}
        {animate(heading, to=270deg, duration=2s, ease="smootherstep")}
        {animate(depth, to=0, duration=2s, ease="smootherstep")}
    </Animation>
</Animation>
```

## Surfaces et séries

| Utiliser | Pour dessiner |
| --- | --- |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | Une hauteur `z = f(x, y)` ou des points `[x, y, z]` renvoyés par `f(u, v)`. |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | Une courbe ou des points en coordonnées de données 3D. |
| `SurfaceGrid`, `Wireframe`, `Path3D`, `Scatter3D`, `Arrow3D` | Une géométrie en coordonnées du monde, telle que `[20pt, 30pt, 0pt]`. |

Les séries à l’intérieur d’une même `Scene3D` partagent sa caméra. Animez la caméra, `depth` ou la
liste des séries avec des signaux. Utilisez `SurfaceGrid` pour une surface avec des sommets dynamiques,
définissez `perspective=true` pour une projection en perspective, et utilisez
`project3d(point, camera, depth=depth)` pour garder une étiquette 2D droite attachée à
un point 3D. Voir [Scene3D](../scene-3d.md) pour les maillages et les solides.

`ax.c2p([x, y, z])` convertit les coordonnées de données en longueurs du monde et
`ax.p2c(point)` effectue la conversion inverse.

## Champs d’écoulement et lignes de courant

`ax.streamline` intègre un rappel de champ vectoriel 3D à partir d’un point d’amorçage, et
`ax.streamlines(f, seeds=...)` trace plusieurs trajectoires avec un style partagé. `dt`
définit le pas d’intégration, `steps` définit le nombre d’étapes et `stride` contrôle
quels échantillons deviennent des points d’ancrage de la courbe. `StreamlineFlash` anime un tracé le long d’une
trajectoire de la progression `0` à `1` (`span=1` dessine le tracé complet avant de l’effacer),
et `point_on_path3d` échantillonne une position dans le monde le long de la courbe.

```ebi-demo-open
fn lorenz(x: Number, y: Number, z: Number): List<Number, 3> {
    return [10 * (y - x), x * (28 - z) - y, x * y - 8 * z / 3]
}

let ax = ThreeDAxes(x_range=[-32, 32, 8], y_range=[-40, 40, 10], z_range=[0, 52, 10],
    x_length=440pt, y_length=400pt, z_length=215pt)
let blue = Color("blue2")
let gold = Color("yellow2")
let left = ax.streamline(lorenz, seed=[10, 10, 10], dt=0.02, steps=1000, stride=2,
    fill=blue, stroke_width=1.2pt)
let right = ax.streamline(lorenz, seed=[10, 10, 10.001], dt=0.02, steps=1000, stride=2,
    fill=gold, stroke_width=1.2pt)

mut heading = -45deg
sig camera = Camera3D(azimuth=heading, elevation=19deg)

<Scene3D camera={camera}>
    {ax.frame(fill=Color("dark2"), stroke_width=0.8pt)}
    {left}{right}
    {Scatter3D([point_on_path3d(left, 1)], radius=2.4pt, fill=blue)}
    {Scatter3D([point_on_path3d(right, 1)], radius=2.4pt, fill=gold)}
</Scene3D>
animate(heading, to=315deg, duration=12s, ease="linear")
```

## Champs de vecteurs

`ax.vector_field` utilise la même signature de rappel pour échantillonner une grille et dessiner des
flèches indiquant le sens de l’écoulement. Les flèches raccourcissent progressivement à proximité de l’espacement de la grille ; utilisez
`max_length` ou `vector_scale` pour contrôler la longueur des flèches. Utilisez
`Arrow3D(start, end)` pour une flèche individuelle en coordonnées du monde.

```ebi-demo-open
fn twist(x: Number, y: Number, z: Number): List<Number, 3> {
    let radius_squared = x * x + y * y
    return [-y, x, radius_squared / (1 + radius_squared)]
}

let ax = ThreeDAxes(x_range=[-2, 2, 2], y_range=[-2, 2, 2], z_range=[-2, 2, 2],
    x_length=150pt, y_length=150pt, z_length=150pt)
let field = ax.vector_field(twist, samples=2, vector_scale=0.38, fill=Color("blue2"))
let up = Arrow3D([0pt, 0pt, -74pt], [0pt, 0pt, 93pt], stroke_width=2pt, fill=Color("orange3"))
mut heading = -65deg
sig camera = Camera3D(azimuth=heading, elevation=28deg)
<Scene3D camera={camera}>{field}{up}</Scene3D>
animate(heading, to=295deg, duration=8s, ease="linear")
```
