# Charts

Start with `Axes()` for a graph or `NumberPlane()` for a grid. The same
coordinates place curves, markers, guides, and labels. Those visuals are
Ebi elements you can place and animate.

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
fn wave(x: Number, phase: Number): Number {
    return sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
<Animation flow="sequence" gap={250ms}>
    {animate(phase, to=PI, duration=1.5s, ease="smooth")}
    {animate(phase, to=TAU, duration=1.5s, ease="smooth")}
</Animation>
```

The curve and marker derive their coordinates from the same signal. Moving
the `Plot` moves its axes and all of its children together. Each series can
also be mounted and animated as an independent element. A plot uses the
x-axis range unless you give it a separate `x_range`. For axes, a third range
value is the tick step. In a plot's sampling range it controls the sampling
step. Ebi lengths such as `320pt` set `x_length` and `y_length`.

## Transition from a flat plot to 3D

```ebi-demo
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
    {animate(heading, to=180deg, duration=3s, ease="linear")}
</Animation>
```

The camera starts directly above the xy-plane and `depth=0` flattens the
z coordinates. The same points gain depth as the camera tilts. Animate the depth and camera angles in parallel, then sequence the orbit after them.

## Add a 3D surface

```ebi-demo
let ax = ThreeDAxes(x_range=[-3, 3, 1], y_range=[-3, 3, 1], z_range=[-2, 2, 1])
fn ripple(x: Number, y: Number): Number {
    return 1.35 * cos(sqrt(x*x + y*y) * 2) + 0.16*x
}
let surface = ax.plot_surface(ripple, samples=24)
mut heading = -55deg
sig camera = Camera3D(azimuth=heading, elevation=28deg)
<Scene3D camera={camera}>{ax.frame()}{surface}</Scene3D>
animate(heading, to=305deg, duration=6s, ease="linear")
```

`plot_surface` takes a height function. `plot_parametric_surface` takes a
function returning `[x, y, z]`, and `plot_parametric_curve` takes three
coordinates from one parameter. Series in one `Scene3D` share its camera.
Set `perspective=true` for perspective, or animate `zoom`, `roll`, or
`elevation`. To keep an annotation upright as the camera moves, place it
at `project3d(point, camera, depth=depth)`. A regular `Text` outside the
plot stays fixed in the frame. The WebGPU depth buffer resolves intersections within a scene. See
[3D scenes](scene-3d.md) for meshes, solid shapes, and object transforms.

## Plot functions, data, and annotations

| Use | To draw |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Cartesian axes, a rectangular grid, polar guides, or a complex plane. Call `frame()` to show it. |
| `NumberLine`, `UnitInterval` | A single labeled horizontal axis. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | A function, a function returning `[x, y]`, or a radius as a function of angle in radians. |
| `ax.plot_implicit_curve(f)` | A level set such as `x*x + y*y - 1 = 0`, with `level=0` by default. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | A line, markers, or bars. Each coordinate pair is `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Area to the axis or to `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | A derivative, an integral from the lower range endpoint, or a secant with rise and run. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Guides and annotations. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | An arrow from the origin, arrows sampled from a vector field, or trajectories through that field. |
| `Surface`, `SurfaceGrid`, `Wireframe`, `Sphere`, `Torus`, `Path3D`, `Scatter3D` | Standalone series for `Scene3D`. Explicit world coordinates use lengths such as `[20pt, 30pt, 0pt]`. |

Use `ax.c2p([x, y])` to position an Ebi element from data. Use
`ax.p2c([x, y])` for the inverse. For a logarithmic axis, set
`x_log_base` or `y_log_base` and use positive range endpoints. On a complex
plane, pass `[real, imaginary]`.

`points` can be a signal on `ax.plot_line_graph` and `ax.scatter`. For 3D,
the camera, depth, and series list can be signals. Use `SurfaceGrid` to supply live vertices for a surface. Mathematical plots
sample pure Ebi functions over the configured axes. To continuously change a scalar function plot,
pass a second `Number` into the callback with `parameter=` as in the first
example. Other sampled curves, contours, and surfaces retain their samples
when the plot is constructed. You can still animate the camera and the
position, rotation, scale, or opacity of the resulting element.

## Show a distribution

```ebi-demo
let xs = LinearScale(domain=[-4, 4], range=[-180pt, 180pt])
let ys = LinearScale(domain=[0, 0.7], range=[92pt, -92pt])
let measured = [-2, -1.5, -1, -0.4, 0, 0.2, 0.7, 1, 1.7, 2]
let bars = <Histogram values={measured} bins={12} normalization="density" x_scale={xs} y_scale={ys} fill="blue4"/>
let estimate = <DensityPlot values={measured} bandwidth={0.5} x_scale={xs} y_scale={ys} fill="orange3"/>
let model = <NormalCurve mean={0} std_dev={1} x_scale={xs} y_scale={ys} shade={false} fill="light3"/>
bars
<Animation>{estimate.create(duration=1s)}{model.create(duration=1s)}</Animation>
wait(500ms)
<Animation>{estimate.uncreate(duration=1s)}{model.uncreate(duration=1s)}</Animation>
```

Try fewer bins or a different bandwidth. The bars show the estimated density
in each bin, the orange curve smooths the estimate, and the light curve shows
the reference model.

## Choose a plot

| Use | To show |
| --- | --- |
| `Scatter`, `LinePlot` | Individual points or a connected series. |
| `AreaPlot`, `BandPlot` | The area below a series or between its `low` and `high` values. |
| `BoxPlot`, `BoxSummary(values)` | A distribution summarized by quartiles. |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Bins, a smoothed estimate, a normal model, or cumulative observations. |
| `Axis`, `Grid`, `Legend` | Ticks, grid lines, and labels. |

`LinearScale` maps a data `domain` to a coordinate `range`. Use `DataRange(values)` to get a domain from the data. Pass lists directly, use a [typed SQL query](data-and-charts.md#sql-queries), or convert a [DataFrame](dataframes.md) with `df.select(["x", "y"]).to_list()`.
