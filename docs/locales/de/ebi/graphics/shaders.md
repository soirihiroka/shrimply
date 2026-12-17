# Shader

Schreibe typisierte Ebi-Funktionen, die zu WebGPU-Shadern für 2D-Texturen, Box-Materialien
und programmierbare 3D-Meshes kompiliert werden, und nutze [partielle Anwendung](../functions.md#partial-application),
um Konstanten und Live-`sig`-Uniforms per Namen zu binden.

## 2D-Pixel-Shader

Jede reine oder `<sig>`-Ebi-Funktion, die `ctx: ShaderContext` entgegennimmt und eine
`Color` zurückgibt, kann `ShaderTexture(shader=...)` oder
[`Material.shader(shader=...)`](materials-and-effects.md#surface-materials) antreiben:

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

### `ShaderContext` und Shader-Teilmenge

- `ctx.u`, `ctx.v` und `ctx.uv` sind normalisierte `0..1`-Koordinaten
  ab der oberen linken Ecke; `ctx.resolution` ist `[width, height]` in
  Pixeln; `ctx.aspect` ist `width / height`; `ctx.dpi` ist die Viewport-DPI.
- Lass `size` bei `ShaderTexture(shader=...)` weg, um automatisch die Pixelgröße
  des darstellenden [`Image`](../elements/media.md) zu übernehmen, oder übergib
  `size=[w, h]`, um eine [`Texture`](textures.md) fester Größe zu backen.
- Einheitenlose `Number`, `Bool`, `Color` und numerische `List`s fester Größe.
  Gebundene `sig`-Argumente werden in jedem Frame neu abgetastet.
- Arithmetik, Vergleiche, `let`, `if`, `return`, konstante Listenindizierung,
  `Rgb`, literale `Color`, `.to_rgb()`-Kanalzugriffe, gemeinsame Mathematikfunktionen
  und Aufrufe reiner Hilfsfunktionen (auf der GPU als 32-Bit-Gleitkommazahlen ausgewertet).
- `shader_wgsl(shader=ripple_shader)` gibt den kompilierten WGSL-Compute-Shader-Quelltext
  als Zeichenkette zurück, ohne einen GPU-Durchlauf auszulösen.

## Gemeinsame CPU- und GPU-Mathematik und Rauschen

Gewöhnliche Ebi-Ausdrücke und GPU-Shader teilen skalare Operationen (`fract`,
`lerp`, `smoothstep`, `clamp`, Trigonometrie), Vektoroperationen auf numerischen
Listen mit 2–4 Elementen (`dot`, `norm`, `normalize` sowie 3-elementiges `cross`,
wobei das Normalisieren eines Nullvektors null ergibt) sowie 2D-Gradientenrauschen
mit analytischen Ableitungen:

| Funktion | Rückgabewert | Gitter und Interpolation |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | Verbessertes Perlin-Rauschen mit quintischer Interpolation auf einem Quadratgitter. |
| `simplex_noise([x, y])` | `[value, dx, dy]` | Simplex-Gradientenrauschen mit radialem Abfall auf einem Dreiecksgitter. |

## 3D-Mesh-Shader

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry) unterstützt vier optionale
GPU-Stufen, um ein bestehendes Mesh zu verschieben und zu schattieren oder Vertices
und Dreiecke prozedural auf der GPU zu erzeugen. Setze `opaque=true`, wenn die
Fragment-Ausgabe immer vollständig deckend ist, um den Transparenz-Durchlauf zu überspringen.

| `Mesh3D`-Parameter | Kontextparameter | Rückgabetyp | Zweck |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | `List<Length, 3>` oder `{position: List<Length, 3>, varying: V}` | Objektkoordinaten-Vertices verschieben und optional bis zu 8 interpolierte Varying-Komponenten ausgeben. |
| `fragment` | `ctx: FragmentContext` (`{position, normal, front_facing: Bool, pixel_size: Length}`), plus optionales `varying: V` | `Color` | Jedes Fragment schattieren; kann bis zu 4 [`Texture`](textures.md)-Argumente binden und `tex.sample(uv, repeat_x=...)` aufrufen. |
| `generate_vertex` (mit `vertex_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `MeshVertex` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | Mesh-Vertices prozedural auf der GPU erzeugen, ohne CPU-Vertexlisten hochzuladen. |
| `generate_triangle` (mit `triangle_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `List<Number, 3>` | Nullbasierte `[i0, i1, i2]`-Vertexindex-Tripel auf der GPU ausgeben. |

### Vertex- und Fragment-Verformung

```ebi-scene
../scenes/mesh_ball.ebi
```

### Prozedurale GPU-Mesh-Erzeugung (Ozean)

Prozedurales Ozean-Mesh, erzeugt auf der GPU mit `generate_vertex` und `generate_triangle`:

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Szenenquelle](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Blender-Rauschoktaven](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
