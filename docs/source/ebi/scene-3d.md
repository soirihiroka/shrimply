# 3D scenes

Place 3D objects inside a `Scene3D` to give them a shared camera and depth buffer. Position the resulting layer in the canvas with the same layout and animation controls as a Box.

```ebi-demo-open
let block = Cube(105pt, fill=Color("blue2"))
let ball = Sphere(radius=48pt, fill=Color("orange2"))
let ring = Torus(radius=62pt, tube_radius=12pt, fill=Color("green3"))
mut spin = 0deg
mut heading = -65deg
sig camera = Camera3D(azimuth=heading, elevation=27deg, perspective=true)
<Scene3D camera={camera}>
    {Transform3D(block, translation=[-65pt, 0pt, 0pt], rotation=[0deg, spin, spin])}
    {Transform3D(ball, translation=[55pt, 20pt, 0pt])}
    {Transform3D(ring, translation=[55pt, 20pt, 0pt], rotation=[spin, 0deg, 0deg])}
</Scene3D>
<Animation flow="parallel">
    {animate(spin, to=360deg, duration=5s, ease="linear")}
    {animate(heading, to=125deg, duration=5s, ease="linear")}
</Animation>
```

`Transform3D` applies uniform scale, x/y/z rotation, then translation. Use a signal for any transform input. The camera accepts `azimuth`, `elevation`, `roll`, `target`, `zoom`, and `focal_distance`. Enable `perspective` for perspective projection.

## Geometry

| Use | To build |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Box-shaped solids. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Round solids with a configurable radius and sampling resolution. |
| `Line3D(start, end)`, `Dot3D(point)` | A cylindrical segment or a spherical marker at a world point. |
| `Mesh3D(points, triangles)` | A mesh with zero-based triangle indices. Each point is `[x, y, z]` in lengths. |
| `SurfaceGrid(points, columns)` | A surface from rows of points, with a fixed number of columns. |
| `Path3D`, `Scatter3D`, `Wireframe` | Screen-width paths, markers, and mesh edges. |

Solids and indexed meshes are shaded by default. Pass `lit=false` to keep the specified fill color. Use a color with alpha for translucency. WebGPU resolves opaque visibility per sample and composites translucent geometry using weighted blending.

## Place plots and annotations in a scene

`ThreeDAxes.frame()`, `ax.plot_surface(f)`, and `ax.plot_parametric_curve(f)` produce objects for the same `Scene3D`. Use `ax.c2p([x, y, z])` to place solids at data coordinates. The [Charts guide](charts.md#transition-from-a-flat-plot-to-3d) shows a face-on view that tilts and gains depth during an animation.

To make an upright label follow a point in the scene, use `project3d(point, camera, depth=depth)` for its 2D position. Place a label directly in the canvas to keep its position independent of the camera.
