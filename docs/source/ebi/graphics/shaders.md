# Shaders

Write typed Ebi functions that compile to WebGPU shaders for 2D textures, box
materials, and programmable 3D meshes, using [partial application](../functions.md#partial-application)
to bind constants and live `sig` uniforms by name.

## 2D pixel shaders

Any pure or `<sig>` Ebi function taking `ctx: ShaderContext` and returning a
`Color` can drive `ShaderTexture(shader=...)` or
[`Material.shader(shader=...)`](materials-and-effects.md#surface-materials):

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase=phase, shadow=Color("dark4"), tint=Color("blue1"))
let plasma_shader = plasma(phase=phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader=ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader=plasma_shader)}/>
    </Box>
</Box>
animate(progress, to=1, duration=6s, ease="linear")
```

### `ShaderContext` and shader subset

- `ctx.u`, `ctx.v`, and `ctx.uv` are normalized `0..1`
  coordinates from the top-left corner; `ctx.resolution` is `[width, height]` in
  pixels; `ctx.aspect` is `width / height`; `ctx.dpi` is the viewport DPI.
- Omit `size` on `ShaderTexture(shader=...)` to match the
  displaying [`Image`](../elements/media.md)'s pixel size automatically, or pass
  `size=[w, h]` to bake a fixed-size [`Texture`](textures.md).
- Unitless `Number`, `Bool`, `Color`, and fixed-size numeric
  `List`s. Bound `sig` arguments re-sample every frame.
- Arithmetic, comparisons, `let`, `if`, `return`, constant
  list indexing, `Rgb`, literal `Color`, `.to_rgb()` channel reads, shared math
  functions, and calls to pure helpers (evaluated in 32-bit float on the GPU).
- `shader_wgsl(shader=ripple_shader)` returns the compiled
  WGSL compute shader source string without dispatching a GPU pass.

## Shared CPU and GPU math and noise

Ordinary Ebi expressions and GPU shaders share scalar operations (`fract`,
`lerp`, `smoothstep`, `clamp`, trigonometry), vector operations on 2–4 element
numeric lists (`dot`, `norm`, `normalize`, and 3-element `cross`, where
normalizing a zero vector returns zero), and 2D gradient noise with analytic
derivatives:

| Function | Returns | Lattice and interpolation |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | Improved Perlin noise with quintic interpolation on a square lattice. |
| `simplex_noise([x, y])` | `[value, dx, dy]` | Simplex gradient noise with radial falloff on a triangular lattice. |

## 3D mesh shaders

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry) supports four optional
GPU stages, either displacing and shading an existing mesh or generating vertices
and triangles procedurally on the GPU. Set `opaque=true` when the fragment
output is always fully opaque to skip the transparency pass.

| `Mesh3D` parameter | Context parameter | Return type | Purpose |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | `List<Length, 3>` or `{position: List<Length, 3>, varying: V}` | Displace object-space vertices and optionally emit up to 8 interpolated varying components. |
| `fragment` | `ctx: FragmentContext` (`{position, normal, front_facing: Bool, pixel_size: Length}`), plus optional `varying: V` | `Color` | Shade each fragment; can bind up to 4 [`Texture`](textures.md) arguments and call `tex.sample(uv, repeat_x=...)`. |
| `generate_vertex` (with `vertex_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `MeshVertex` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | Build mesh vertices procedurally on the GPU without uploading CPU vertex lists. |
| `generate_triangle` (with `triangle_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `List<Number, 3>` | Emit zero-based `[i0, i1, i2]` vertex index triples on the GPU. |

### Vertex and fragment deformation

```ebi-scene
../scenes/mesh_ball.ebi
```

### Procedural GPU mesh generation (ocean)

Procedural ocean mesh generated on the GPU with `generate_vertex` and `generate_triangle`:

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Scene source](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Blender noise octaves](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
