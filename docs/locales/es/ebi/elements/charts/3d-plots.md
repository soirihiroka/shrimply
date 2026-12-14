# Gráficos 3D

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

## Superficies y series

| Usa | Para dibujar |
| --- | --- |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | Una altura `z = f(x, y)` o puntos `[x, y, z]` devueltos por `f(u, v)`. |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | Una curva o puntos en coordenadas de datos 3D. |
| `SurfaceGrid`, `Wireframe`, `Path3D`, `Scatter3D`, `Arrow3D` | Geometría en coordenadas del mundo, como `[20pt, 30pt, 0pt]`. |

Las series dentro de una misma `Scene3D` comparten su cámara. Anima la cámara, `depth` o
la lista de series con señales. Usa `SurfaceGrid` para una superficie con vértices dinámicos,
establece `perspective=true` para proyección en perspectiva y usa
`project3d(point, camera, depth=depth)` para mantener una etiqueta 2D vertical unida a
un punto 3D. Consulta [Scene3D](../scene-3d.md) para ver mallas y sólidos.

`ax.c2p([x, y, z])` convierte coordenadas de datos a longitudes del mundo y
`ax.p2c(point)` realiza la conversión inversa.

## Campos de flujo y líneas de corriente

`ax.streamline` integra una función de retorno de campo vectorial 3D desde un punto semilla, y
`ax.streamlines(f, seeds=...)` traza varios recorridos con un estilo compartido. `dt`
establece el paso de integración, `steps` establece el número de pasos y `stride` controla
qué muestras se convierten en anclas de la curva. `StreamlineFlash` anima un trazo a lo largo de un
recorrido desde el progreso `0` hasta `1` (`span=1` dibuja el trazo completo antes de borrarlo),
y `point_on_path3d` muestrea una posición del mundo a lo largo de la curva.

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

## Campos vectoriales

`ax.vector_field` usa la misma firma de función de retorno para muestrear una cuadrícula y dibujar
flechas que muestran la dirección del flujo. Las flechas se acortan suavemente cerca del espaciado de la cuadrícula; usa
`max_length` o `vector_scale` para controlar la longitud de las flechas. Usa
`Arrow3D(start, end)` para una flecha individual en coordenadas del mundo.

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
