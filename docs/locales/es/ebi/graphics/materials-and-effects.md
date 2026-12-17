# Materiales y efectos

Dale a una [`Box`](../layout.md) un acabado físico o procedural con `material=...`,
o adjunta ajustes de píxeles en GPU tras el renderizado a capas visuales con `effects=[...]`.

## Materiales de superficie

Una `Box` acepta un `Material` junto con sus atributos de disposición y esquinas
(usa `corner_style="continuous"` para esquinas squircle suaves):

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur=4pt, refraction=14pt, tint=Color("yellow1").alpha(24%))
let highlight = sheen(sweep=sweep, shade=Color("dark4"), shine=Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous"
            material={Material.marble(color=Color("green1"), vein=Color("green5"), contrast=0.65)}/>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader=highlight)}/>
    </Box>
</Box>

animate(progress, to=1, duration=1.8s, ease="linear")
wait(350ms)
```

| Material | Parámetros y comportamiento |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | Refracta y desenfoca el dibujo previo en la misma capa, con un borde iluminado y un bisel que responden al brillo del fondo (`blur` y `refraction` en puntos; el canal alfa de `tint` define la intensidad del tinte). |
| `Material.paper(color?, grain?, scale?, seed?)` | Fibras finas y un sutil ruido de gradiente (`grain` en `0..1`, `scale` en `0.01..100`). Los valores enteros de `seed` se repiten de forma determinista; los valores fraccionarios hacen un fundido cruzado entre patrones vecinos. |
| `Material.eggshell(color?, grain?, scale?)` | Acabado mate granulado con una suave variación tonal bajo el grano; comparte `color`, `grain` y `scale` con `paper`. |
| `Material.marble(color?, vein?, contrast?, scale?)` | Piedra con vetas suaves (`color` y `vein` toman por defecto `light1` y `light5`; `contrast` en `0..1`, por defecto `0.35`; `scale` en `0.01..100`). |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | Haces superpuestos de trazos de tinta dibujados sobre el `fill` de la caja (por defecto: `50` trazos por cada 100pt, `0.45pt` de grosor, alrededor de `45deg`; `roughness` en `0..1`; `crosshatch=false` mantiene una sola dirección principal). |
| `Material.shader(shader)` | Evalúa un [shader de píxeles 2D](shaders.md#2d-pixel-shaders) (`ShaderContext -> Color`) sobre la superficie de la caja y se actualiza en vivo cuando cambian los argumentos `sig` enlazados. |

### Papel, cáscara de huevo y tramado

Los acabados de superficie permanecen anclados a su `Box` cuando esta se traslada o rota:

```ebi-demo-open
let blue = Color("blue1")
mut seed = 0
sig animated_paper = Material.paper(color=blue, seed=seed)
let ink = Color("dark4").alpha(72%)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Animated paper</Text>
        <Box w-full h-134 rounded-6 material={animated_paper}/>
    </Box>
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-134 rounded-6 material={Material.eggshell(color=blue)}/>
    </Box>
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-134 rounded-6 fill="light2" material={Material.hatches(color=ink)}/>
    </Box>
</Box>

animate(seed, to=2, duration=2.4s, ease="linear")
animate(seed, to=0, duration=2.4s, ease="linear")
```

## Efectos de píxel en GPU

Pasa hasta ocho valores `Effect` en `effects=[...]` sobre una [`Image`](../elements/media.md),
un [`Video`](../elements/media.md#video), una `Box` con `Material` o una capa completa de
[`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry). Los efectos se ejecutan en el
orden de la lista en la GPU y aceptan señales en vivo:

```ebi-demo-open
let base = Material.marble(color=Color("blue1"), vein=Color("blue5"), contrast=0.75)
mut stops = 0

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Color correction</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.color_correction(exposure=stops, hue=40deg * stops)]}/>
    </Box>
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Duotone</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.duotone(shadow=Color("dark5"), highlight=Color("orange2"))]}/>
    </Box>
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Posterize</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.posterize(levels=5)]}/>
    </Box>
</Box>

animate(stops, to=1.1, duration=1.5s, ease="smootherstep")
animate(stops, to=0, duration=1.5s, ease="smootherstep")
```

| Efecto | Parámetros |
| --- | --- |
| `Effect.color_correction(...)` | `exposure` (pasos EV, por defecto `0`), `gamma` (`1`), `temperature`, `tint`, `brightness`, `contrast`, `hue` (`Angle`, `0deg`), `saturation` (`1`), `value` (`1`). |
| `Effect.invert(amount=1)` | Mezcla hacia los canales RGB invertidos (`0..1`). |
| `Effect.posterize(levels=6)` | Cuantiza los canales de color en bandas discretas. |
| `Effect.duotone(shadow, highlight)` | Asigna la luminancia entre dos extremos `Color`. |
| `Effect.threshold(threshold=0.5, low, high)` | Divide los píxeles en un umbral de luminancia hacia los colores `low` y `high`. |
| `Effect.channel_mixer(red, green, blue)` | Reasigna los canales de salida RGB a partir de listas de pesos de 3 elementos `[r, g, b]`. |
