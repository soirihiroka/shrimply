# Shader

Scrivi funzioni Ebi tipizzate che compilano in shader WebGPU per texture 2D,
materiali di box e mesh 3D programmabili, usando l'[applicazione parziale](../functions.md#partial-application)
per associare per nome costanti e uniform `sig` dal vivo.

## Shader di pixel 2D

Qualsiasi funzione Ebi pura o `<sig>` che accetta `ctx: ShaderContext` e restituisce un
`Color` può pilotare `ShaderTexture(shader=...)` o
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

### `ShaderContext` e sottoinsieme shader

- `ctx.u`, `ctx.v` e `ctx.uv` sono coordinate normalizzate in `0..1`
  dall'angolo in alto a sinistra; `ctx.resolution` è `[width, height]` in
  pixel; `ctx.aspect` è `width / height`; `ctx.dpi` è il DPI del viewport.
- Ometti `size` in `ShaderTexture(shader=...)` per adattare automaticamente le dimensioni
  in pixel dell'[`Image`](../elements/media.md) che la visualizza, oppure passa
  `size=[w, h]` per generare una [`Texture`](textures.md) di dimensioni fisse.
- `Number` adimensionali, `Bool`, `Color` e `List` numeriche di dimensione fissa.
  Gli argomenti `sig` associati vengono ricampionati a ogni fotogramma.
- Aritmetica, confronti, `let`, `if`, `return`, indicizzazione costante di liste,
  `Rgb`, `Color` letterali, letture dei canali `.to_rgb()`, funzioni matematiche
  condivise e chiamate a funzioni ausiliarie pure (valutate in float a 32 bit sulla GPU).
- `shader_wgsl(shader=ripple_shader)` restituisce la stringa del sorgente del
  compute shader WGSL compilato senza eseguire un passaggio GPU.

## Matematica e rumore condivisi tra CPU e GPU

Le espressioni Ebi ordinarie e gli shader GPU condividono operazioni scalari (`fract`,
`lerp`, `smoothstep`, `clamp`, trigonometria), operazioni vettoriali su liste numeriche
di 2–4 elementi (`dot`, `norm`, `normalize` e `cross` a 3 elementi, dove la normalizzazione
di un vettore nullo restituisce zero) e rumore di gradiente 2D con derivate analitiche:

| Funzione | Restituisce | Reticolo e interpolazione |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | Rumore di Perlin migliorato con interpolazione quintica su un reticolo quadrato. |
| `simplex_noise([x, y])` | `[value, dx, dy]` | Rumore di gradiente simplex con attenuazione radiale su un reticolo triangolare. |

## Shader di mesh 3D

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry) supporta quattro stadi GPU
opzionali, sia per spostare e ombreggiare una mesh esistente sia per generare vertici
e triangoli proceduralmente sulla GPU. Imposta `opaque=true` quando l'output del
frammento è sempre completamente opaco per saltare il passaggio di trasparenza.

| Parametro di `Mesh3D` | Parametro di contesto | Tipo di ritorno | Scopo |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | `List<Length, 3>` o `{position: List<Length, 3>, varying: V}` | Sposta i vertici nello spazio oggetto ed emette opzionalmente fino a 8 componenti `varying` interpolati. |
| `fragment` | `ctx: FragmentContext` (`{position, normal, front_facing: Bool, pixel_size: Length}`), più `varying: V` opzionale | `Color` | Ombreggia ogni frammento; può associare fino a 4 argomenti [`Texture`](textures.md) e chiamare `tex.sample(uv, repeat_x=...)`. |
| `generate_vertex` (con `vertex_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `MeshVertex` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | Costruisce i vertici della mesh proceduralmente sulla GPU senza caricare liste di vertici dalla CPU. |
| `generate_triangle` (con `triangle_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `List<Number, 3>` | Emette terne di indici di vertice in base zero `[i0, i1, i2]` sulla GPU. |

### Deformazione di vertici e frammenti

```ebi-scene
../scenes/mesh_ball.ebi
```

### Generazione procedurale di mesh su GPU (oceano)

Mesh oceanica procedurale generata sulla GPU con `generate_vertex` e `generate_triangle`:

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Sorgente della scena](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Ottave di rumore di Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
