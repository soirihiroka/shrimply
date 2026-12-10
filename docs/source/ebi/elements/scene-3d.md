# Scene3D

Place 3D objects inside a `Scene3D` to give them a shared camera and depth buffer. Position the resulting layer in the canvas with the same layout and animation controls as a Box.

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

`Transform3D` applies uniform scale, x/y/z rotation, then translation. Use a signal for any transform input. The camera accepts `azimuth`, `elevation`, `roll`, `target`, `zoom`, and `focal_distance`. Enable `perspective` for perspective projection.

## Geometry

| Use | To build |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Box-shaped solids. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Round solids with a configurable radius and sampling resolution. |
| `Line3D(start, end)`, `Dot3D(point)` | A cylindrical segment or a spherical marker at a world point. |
| `Arrow3D(start, end)` | A depth-tested arrow with a screen-facing head. |
| `Mesh3D(points, triangles)` | A mesh with zero-based triangle indices. Each point is `[x, y, z]` in lengths. |
| `SurfaceGrid(points, columns)` | A surface from rows of points, with a fixed number of columns. |
| `Path3D`, `Scatter3D`, `Wireframe` | Screen-width paths, markers, and mesh edges. |

Solids and indexed meshes are shaded by default. Use `smooth=true` on `Sphere`, `Torus`, or `Dot3D` to interpolate lighting across the surface. A `Mesh3D` can supply one direction in `normals` for each vertex. The demo centers a smooth-shaded ball in the opening of a flat-shaded torus. The cube is also flat-shaded. Pass `lit=false` to keep the specified fill color. Use a color with alpha for translucency. WebGPU resolves opaque visibility per sample and composites translucent geometry using weighted blending.

## Place plots and annotations in a scene

`ThreeDAxes.frame()`, `ax.plot_surface(f)`, and `ax.plot_parametric_curve(f)` produce objects for the same `Scene3D`. Use `ax.c2p([x, y, z])` to place solids at data coordinates. See [3D plots](charts/3d-plots.md) for camera transitions, surfaces, streamlines, and vector fields.

To make an upright label follow a point in the scene, use `project3d(point, camera, depth=depth)` for its 2D position. Place a label directly in the canvas to keep its position independent of the camera.

## Mesh shaders

Set `opaque = true` on a `Mesh3D` whose fragment shader or fill always outputs
fully opaque color so WebGPU can skip its transparency pass.

```ebi-demo-open
fn stretch(ctx: VertexContext): List<Length, 3> {
    let p = ctx.position
    return [p[0], p[1], p[2] * 1.4]
}

fn shade(ctx: FragmentContext): Color {
    let light = 0.25 + 0.75 * max(0, ctx.normal[0] * 0.6 + ctx.normal[2] * 0.8)
    return Rgb(0.3 * light, 0.7 * light, light)
}

let ball = Sphere(radius=54pt, smooth=true)
<Scene3D>
    {Mesh3D(ball.points, ball.triangles, normals=ball.normals, vertex=stretch, fragment=shade)}
</Scene3D>
```

### Animated ocean

The GPU generates three mesh levels with 289, 145, and 73 vertices across.
Triangles connect neighboring levels along their shared edges. Wave bands fade
as their wavelengths approach the local mesh or pixel spacing.
A gentle long swell underlies two stronger
middle-scale bands and a finer layer of geometric chop. The long swell and
primary waves use improved Perlin noise, followed by simplex noise for the
secondary waves and chop. A simplex warp varies the spacing and direction of
the crests. The vertex shader displaces the mesh and computes subsurface
scattering for backlit crests. The fragment shader uses the same wave field
for the surface normal, adds broken whitecaps on high crests, and uses
`FragmentContext.pixel_size` to filter eight octaves of simplex ripples.
The sky and Fresnel reflections sample the same remotely loaded HDR panorama.

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Scene source](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Blender noise octaves](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
