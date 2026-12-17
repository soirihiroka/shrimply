# Shadery

Pisz typowane funkcje Ebi kompilujące się do shaderów WebGPU dla tekstur 2D,
materiałów boxów i programowalnych siatek 3D, wykorzystując [częściową aplikację](../functions.md#partial-application)
do wiązania stałych i żywych uniformów `sig` według nazwy.

## Shadery pikseli 2D

Dowolna czysta lub `<sig>` funkcja Ebi przyjmująca `ctx: ShaderContext` i zwracająca
`Color` może zasilać `ShaderTexture(shader=...)` lub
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

### `ShaderContext` i podzbiór shaderowy

- `ctx.u`, `ctx.v` oraz `ctx.uv` to znormalizowane współrzędne `0..1`
  od lewego górnego narożnika; `ctx.resolution` to `[width, height]` w pikselach;
  `ctx.aspect` to `width / height`; `ctx.dpi` to DPI obszaru widoku.
- Pomiń `size` w `ShaderTexture(shader=...)`, aby automatycznie dopasować rozmiar
  w pikselach do wyświetlającego elementu [`Image`](../elements/media.md), lub przekaż
  `size=[w, h]`, aby wygenerować [`Texture`](textures.md) o stałym rozmiarze.
- Bezjednostkowe `Number`, `Bool`, `Color` oraz liczbowe listy `List` o stałym rozmiarze.
  Powiązane argumenty `sig` są próbkowane ponownie w każdej klatce.
- Arytmetyka, porównania, `let`, `if`, `return`, indeksowanie list stałym indeksem,
  `Rgb`, literały `Color`, odczyty kanałów `.to_rgb()`, współdzielone funkcje matematyczne
  oraz wywołania czystych funkcji pomocniczych (obliczane na GPU jako 32-bitowe liczby zmiennoprzecinkowe).
- `shader_wgsl(shader=ripple_shader)` zwraca skompilowany kod źródłowy compute shadera
  WGSL jako łańcuch znaków bez uruchamiania przebiegu na GPU.

## Wspólna matematyka i szum dla CPU i GPU

Zwykłe wyrażenia Ebi i shadery GPU współdzielą operacje skalarne (`fract`, `lerp`,
`smoothstep`, `clamp`, trygonometria), operacje wektorowe na listach liczbowych o 2–4
elementach (`dot`, `norm`, `normalize` oraz 3-elementowy `cross`, gdzie normalizacja
wektora zerowego zwraca zero) oraz 2D szum gradientowy z pochodnymi analitycznymi:

| Funkcja | Zwraca | Siatka i interpolacja |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | Ulepszony szum Perlina z interpolacją piątego stopnia na siatce kwadratowej. |
| `simplex_noise([x, y])` | `[value, dx, dy]` | Szum gradientowy simplex ze spadkiem radialnym na siatce trójkątnej. |

## Shadery siatek 3D

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry) obsługuje cztery opcjonalne
etapy GPU — do przemieszczania i cieniowania istniejącej siatki albo proceduralnego
generowania wierzchołków i trójkątów na GPU. Ustaw `opaque=true`, gdy wynik fragmentu
jest zawsze w pełni nieprzezroczysty, aby pominąć przebieg przezroczystości.

| Parametr `Mesh3D` | Parametr kontekstu | Typ zwracany | Zastosowanie |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | `List<Length, 3>` lub `{position: List<Length, 3>, varying: V}` | Przemieszcza wierzchołki w przestrzeni obiektu i opcjonalnie emituje do 8 interpolowanych składowych `varying`. |
| `fragment` | `ctx: FragmentContext` (`{position, normal, front_facing: Bool, pixel_size: Length}`) oraz opcjonalne `varying: V` | `Color` | Cieniuje każdy fragment; może wiązać do 4 argumentów [`Texture`](textures.md) i wywoływać `tex.sample(uv, repeat_x=...)`. |
| `generate_vertex` (z `vertex_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `MeshVertex` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | Proceduralnie buduje wierzchołki siatki na GPU bez przesyłania list wierzchołków z CPU. |
| `generate_triangle` (z `triangle_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `List<Number, 3>` | Emituje indeksowane od zera trójki indeksów wierzchołków `[i0, i1, i2]` na GPU. |

### Deformacja wierzchołków i fragmentów

```ebi-scene
../scenes/mesh_ball.ebi
```

### Proceduralne generowanie siatki na GPU (ocean)

Proceduralna siatka oceanu wygenerowana na GPU za pomocą `generate_vertex` i `generate_triangle`:

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Źródło sceny](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Oktawy szumu w Blenderze](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
