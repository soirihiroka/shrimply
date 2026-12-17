# Shaders

Escreva funções Ebi tipadas que compilam para shaders WebGPU para texturas 2D,
materiais de caixa e malhas 3D programáveis, usando [aplicação parcial](../functions.md#partial-application)
para vincular constantes e uniforms `sig` ao vivo pelo nome.

## Shaders de pixel 2D

Qualquer função Ebi pura ou `<sig>` que receba `ctx: ShaderContext` e retorne uma
`Color` pode alimentar `ShaderTexture(shader=...)` ou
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

### `ShaderContext` e subconjunto de shader

- `ctx.u`, `ctx.v` e `ctx.uv` são coordenadas normalizadas em `0..1`
  a partir do canto superior esquerdo; `ctx.resolution` é `[width, height]` em
  pixels; `ctx.aspect` é `width / height`; `ctx.dpi` é o DPI da viewport.
- Omita `size` em `ShaderTexture(shader=...)` para corresponder automaticamente ao tamanho
  em pixels da [`Image`](../elements/media.md) que a exibe, ou passe `size=[w, h]`
  para gerar uma [`Texture`](textures.md) de tamanho fixo.
- `Number` sem unidade, `Bool`, `Color` e `List` numéricas de tamanho fixo.
  Argumentos `sig` vinculados são reamostrados a cada quadro.
- Aritmética, comparações, `let`, `if`, `return`, indexação constante de listas,
  `Rgb`, literais `Color`, leituras de canais `.to_rgb()`, funções matemáticas
  compartilhadas e chamadas a funções auxiliares puras (avaliadas em float de 32 bits na GPU).
- `shader_wgsl(shader=ripple_shader)` retorna a string com o código-fonte do
  compute shader WGSL compilado sem disparar uma passagem na GPU.

## Matemática e ruído compartilhados entre CPU e GPU

Expressões Ebi comuns e shaders de GPU compartilham operações escalares (`fract`,
`lerp`, `smoothstep`, `clamp`, trigonometria), operações vetoriais em listas numéricas
de 2–4 elementos (`dot`, `norm`, `normalize` e `cross` de 3 elementos, onde normalizar
um vetor nulo retorna zero) e ruído de gradiente 2D com derivadas analíticas:

| Função | Retorna | Malha e interpolação |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | Ruído Perlin aprimorado com interpolação quíntica em uma malha quadrada. |
| `simplex_noise([x, y])` | `[value, dx, dy]` | Ruído de gradiente simplex com decaimento radial em uma malha triangular. |

## Shaders de malha 3D

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry) oferece suporte a quatro estágios
opcionais de GPU, tanto para deslocar e sombrear uma malha existente quanto para gerar
vértices e triângulos proceduralmente na GPU. Defina `opaque=true` quando a saída do
fragmento for sempre totalmente opaca para pular a passagem de transparência.

| Parâmetro de `Mesh3D` | Parâmetro de contexto | Tipo de retorno | Finalidade |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | `List<Length, 3>` ou `{position: List<Length, 3>, varying: V}` | Desloca vértices no espaço do objeto e opcionalmente emite até 8 componentes `varying` interpolados. |
| `fragment` | `ctx: FragmentContext` (`{position, normal, front_facing: Bool, pixel_size: Length}`), mais `varying: V` opcional | `Color` | Sombreia cada fragmento; pode vincular até 4 argumentos [`Texture`](textures.md) e chamar `tex.sample(uv, repeat_x=...)`. |
| `generate_vertex` (com `vertex_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `MeshVertex` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | Constrói vértices de malha proceduralmente na GPU sem enviar listas de vértices da CPU. |
| `generate_triangle` (com `triangle_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `List<Number, 3>` | Emite triplas de índices de vértices com base zero `[i0, i1, i2]` na GPU. |

### Deformação de vértices e fragmentos

```ebi-scene
../scenes/mesh_ball.ebi
```

### Geração procedural de malha na GPU (oceano)

Malha oceânica procedural gerada na GPU com `generate_vertex` e `generate_triangle`:

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Código-fonte da cena](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Oitavas de ruído do Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
