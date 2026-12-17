# 2D and 3D Scenes

`Scene2D` and `Scene3D` frame elements or 3D objects through an animatable
camera, and expose matching projection helpers so upright 2D callouts can track
world-space points.

| Dimension | Container | Camera | World ↔ screen projection |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` and `unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)` (alias `Plot3D`) | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

Both containers are regular `Element`s you can size, clip (`overflow="hidden"`),
and place inside a [`Box`](../layout.md). Keep fixed HUD overlays and upright
labels outside the scene container so camera rotation and zoom do not distort
their typography.

## 2D scenes and cameras

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)` centers `target` inside the
  `Scene2D` viewport. `zoom` must remain positive; positive `rotation` turns the
  camera clockwise (rotating visible content counterclockwise).
- `project2d(point, camera)` maps a 2D world point to screen coordinates
  relative to the view center (for upright labels such as *Finish* above), and
  `unproject2d(position, camera)` maps back. Both accept reactive `sig` values.
- Inside or outside a `Scene2D`, use
  [`Attach(...)`](../layout.md#attachments-and-layout-queries) when one 2D
  element should follow another element's layout bounds directly.

## 3D scenes and geometry

Place 3D solids, meshes, and [3D plots](../charts/3d-plots.md) inside one
`Scene3D` so they share a live camera and WebGPU depth buffer:

```ebi-demo-open
let block = Cube(84pt, fill=Color("blue2"))
let ball = Sphere(radius=39pt, samples=28, smooth=true, fill=Color("orange2"))
let ring = Torus(radius=62pt, tube_radius=12pt, samples=28, smooth=false, fill=Color("green3"))
let center = [72pt, 0pt, 0pt]
mut spin = 0deg
mut heading = -75deg
sig camera = Camera3D(azimuth=heading, elevation=22deg, zoom=0.82, perspective=true)
<Scene3D camera={camera}>
    {Transform3D(block, translation=[-101pt, 0pt, 0pt], rotation=[0deg, spin, spin])}
    {Transform3D(ball, translation=center)}
    {Transform3D(ring, translation=center, rotation=[68deg + spin, 0deg, 0deg])}
</Scene3D>
<Animation flow="parallel">
    {animate(spin, to=360deg, duration=6s, ease="linear")}
    <Animation flow="sequence">
        {animate(heading, to=-105deg, duration=3s, ease="smootherstep")}
        {animate(heading, to=-75deg, duration=3s, ease="smootherstep")}
    </Animation>
</Animation>
```

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])`
applies uniform scale, XYZ rotation, and translation in that order; any input
accepts a signal.

### Solids, primitives, and meshes

| Constructor | Geometry |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Box-shaped solids. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Curved solids with configurable `radius` and `samples` (`smooth=true` on `Sphere`, `Torus`, or `Dot3D` interpolates surface normals). |
| `Line3D(start, end)`, `Dot3D(point)`, `Arrow3D(start, end)` | Cylindrical segment, spherical point marker, and depth-tested arrow with a screen-facing head. |
| `Mesh3D(points, triangles, normals=...)` | Indexed triangle mesh (`[x, y, z]` points in lengths, zero-based index triples, optional per-vertex `normals`, and optional [GPU mesh shaders](../graphics/shaders.md#3d-mesh-shaders)). |
| `SurfaceGrid(points, columns)` | Live-vertex surface built from row-major points with a fixed column count. |
| `Path3D`, `Scatter3D`, `Wireframe` | Screen-width 3D polylines, point clouds, and mesh edges. |

Solids and meshes are lit by default; pass `lit=false` for flat unlit color, or
use a translucent `Color` for transparency.

### Combining 3D plots, labels, and shaders

- `ThreeDAxes` objects (`ax.frame()`, `ax.plot_surface(f)`,
  `ax.plot_parametric_curve(f)`) mount directly inside `Scene3D`, and
  `ax.c2p([x, y, z])` converts data coordinates to world lengths; see
  [3D Plots and Fields](../charts/3d-plots.md).
- Bind a label's `position` to
  `project3d(world_point, camera, depth=depth)` outside `Scene3D` so it tracks
  the 3D point while staying flat on screen.
- See
  [GPU Shaders](../graphics/shaders.md#3d-mesh-shaders).
