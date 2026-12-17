# 3D Plots

Plot 3D curves, surfaces, streamlines, and vector fields on `ThreeDAxes` inside
a [`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry). Animating `depth`
from `0` to `1` transitions smoothly between a flat overhead chart and full 3D
projection:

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

## Surfaces and 3D series

| Method | Draws |
| --- | --- |
| `ax.frame()` | 3D axis rulers and tick marks for mounting inside `Scene3D`. |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | Height field `z = f(x, y)` or parametric `[x, y, z] = f(u, v)` (pass `parameter=` for live signals, and keep live 3D series inside `Scene3D` or a `sig` binding). |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | 3D curves, polylines, and point clouds in data coordinates. |
| `ax.c2p([x, y, z])`, `ax.p2c(point)` | Convert between 3D data coordinates and world-space lengths (for placing [3D solids, arrows, or `project3d` labels](../elements/scenes.md#3d-scenes-and-geometry)). |

## Flow fields and streamlines

`ax.streamline(f, seed=..., dt=..., steps=..., stride=...)` integrates a 3D
velocity callback `[vx, vy, vz] = f(x, y, z)` from one seed point, while
`ax.streamlines(f, seeds=...)` traces a batch with shared styling.
`point_on_path3d(curve, progress)` samples a world point along the trajectory,
and `StreamlineFlash` animates a traveling pulse along it:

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

## Vector fields

`ax.vector_field(f, samples=..., vector_scale=..., max_length=...)` samples the
same 3D callback on a regular lattice and draws scaled direction arrows that
taper smoothly near grid spacing:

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
