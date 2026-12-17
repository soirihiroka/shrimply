# Grafici 3D

Traccia curve 3D, superfici, linee di flusso e campi vettoriali su `ThreeDAxes`
all'interno di una [`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry).
Animare `depth` da `0` a `1` crea una transizione fluida tra un grafico piatto
dall'alto e una proiezione 3D completa:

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

## Superfici e serie 3D

| Metodo | Disegna |
| --- | --- |
| `ax.frame()` | Righelli degli assi 3D e tacche da montare dentro `Scene3D`. |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | Campo di altezza `z = f(x, y)` o superficie parametrica `[x, y, z] = f(u, v)` (passa `parameter=` per segnali live e mantieni le serie 3D live dentro `Scene3D` o in un binding `sig`). |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | Curve 3D, polilinee e nuvole di punti in coordinate dei dati. |
| `ax.c2p([x, y, z])`, `ax.p2c(point)` | Converte tra coordinate dei dati 3D e lunghezze nello spazio mondo (per posizionare [solidi 3D, frecce o etichette `project3d`](../elements/scenes.md#3d-scenes-and-geometry)). |

## Campi di flusso e linee di flusso

`ax.streamline(f, seed=..., dt=..., steps=..., stride=...)` integra una callback
di velocità 3D `[vx, vy, vz] = f(x, y, z)` da un singolo punto seme, mentre
`ax.streamlines(f, seeds=...)` traccia un lotto con stile condiviso.
`point_on_path3d(curve, progress)` campiona un punto nello spazio mondo lungo la
traiettoria, e `StreamlineFlash` anima un impulso che la percorre:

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

## Campi vettoriali

`ax.vector_field(f, samples=..., vector_scale=..., max_length=...)` campiona la
stessa callback 3D su un reticolo regolare e disegna frecce di direzione in
scala che si accorciano dolcemente vicino alla spaziatura della griglia:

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
