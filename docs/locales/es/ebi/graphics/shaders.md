# Shaders

Escribe funciones de Ebi tipadas que se compilan a shaders de WebGPU para texturas 2D,
materiales de cajas y mallas 3D programables, usando [aplicación parcial](../functions.md#partial-application)
para enlazar constantes y uniforms `sig` en vivo por nombre.

## Shaders de píxeles 2D

Cualquier función de Ebi pura o `<sig>` que reciba `ctx: ShaderContext` y devuelva un
`Color` puede impulsar `ShaderTexture(shader=...)` o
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

### `ShaderContext` y subconjunto de shaders

- `ctx.u`, `ctx.v` y `ctx.uv` son coordenadas normalizadas en `0..1`
  desde la esquina superior izquierda; `ctx.resolution` es `[width, height]` en
  píxeles; `ctx.aspect` es `width / height`; `ctx.dpi` es el DPI del viewport.
- Omite `size` en `ShaderTexture(shader=...)` para igualar automáticamente el tamaño
  en píxeles de la [`Image`](../elements/media.md) que la muestra, o pasa
  `size=[w, h]` para generar una [`Texture`](textures.md) de tamaño fijo.
- `Number` sin unidades, `Bool`, `Color` y `List` numéricas de tamaño fijo.
  Los argumentos `sig` enlazados se vuelven a muestrear en cada fotograma.
- Aritmética, comparaciones, `let`, `if`, `return`, indexación de listas con
  índice constante, `Rgb`, `Color` literal, lecturas de canales `.to_rgb()`,
  funciones matemáticas compartidas y llamadas a funciones auxiliares puras
  (evaluadas en coma flotante de 32 bits en la GPU).
- `shader_wgsl(shader=ripple_shader)` devuelve la cadena con el código fuente del
  shader de cómputo WGSL compilado sin lanzar una pasada en la GPU.

## Matemáticas y ruido compartidos en CPU y GPU

Las expresiones ordinarias de Ebi y los shaders de GPU comparten operaciones escalares (`fract`,
`lerp`, `smoothstep`, `clamp`, trigonometría), operaciones vectoriales en listas numéricas
de 2–4 elementos (`dot`, `norm`, `normalize` y `cross` de 3 elementos, donde
normalizar un vector nulo devuelve cero) y ruido de gradiente 2D con derivadas
analíticas:

| Función | Devuelve | Retícula e interpolación |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | Ruido Perlin mejorado con interpolación quíntica sobre una retícula cuadrada. |
| `simplex_noise([x, y])` | `[value, dx, dy]` | Ruido de gradiente simplex con atenuación radial sobre una retícula triangular. |

## Shaders de mallas 3D

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry) admite cuatro etapas opcionales
de GPU, ya sea desplazando y sombreando una malla existente o generando vértices
y triángulos proceduralmente en la GPU. Establece `opaque=true` cuando la salida de
fragmento sea siempre completamente opaca para omitir la pasada de transparencia.

| Parámetro de `Mesh3D` | Parámetro de contexto | Tipo de retorno | Propósito |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | `List<Length, 3>` o `{position: List<Length, 3>, varying: V}` | Desplazar vértices en espacio de objeto y emitir opcionalmente hasta 8 componentes `varying` interpolados. |
| `fragment` | `ctx: FragmentContext` (`{position, normal, front_facing: Bool, pixel_size: Length}`), más `varying: V` opcional | `Color` | Sombrear cada fragmento; puede enlazar hasta 4 argumentos [`Texture`](textures.md) y llamar a `tex.sample(uv, repeat_x=...)`. |
| `generate_vertex` (con `vertex_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `MeshVertex` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | Construir vértices de malla proceduralmente en la GPU sin subir listas de vértices desde la CPU. |
| `generate_triangle` (con `triangle_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `List<Number, 3>` | Emitir tripletas de índices de vértices base cero `[i0, i1, i2]` en la GPU. |

### Deformación de vértices y fragmentos

```ebi-scene
../scenes/mesh_ball.ebi
```

### Generación procedural de mallas en GPU (océano)

Malla oceánica procedural generada en la GPU con `generate_vertex` y `generate_triangle`:

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Código fuente de la escena](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Octavas de ruido de Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
