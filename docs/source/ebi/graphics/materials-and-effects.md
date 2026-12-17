# Materials and Effects

Give a [`Box`](../layout.md) a physical or procedural finish with `material=...`,
or attach post-render GPU pixel adjustments to visual layers with `effects=[...]`.

## Surface materials

A `Box` accepts one `Material` alongside its layout and corner attributes
(use `corner_style="continuous"` for smooth squircle corners):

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

| Material | Parameters and behavior |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | Refracts and blurs earlier drawing in the same layer, with a lit rim and bevel that respond to backdrop brightness (`blur` and `refraction` in points; `tint` alpha sets tint strength). |
| `Material.paper(color?, grain?, scale?, seed?)` | Fine fibers and subtle gradient noise (`grain` in `0..1`, `scale` in `0.01..100`). Whole-number `seed`s repeat deterministically; fractional `seed`s crossfade neighboring patterns. |
| `Material.eggshell(color?, grain?, scale?)` | Pebbled matte finish with soft tonal variation beneath the grain, sharing `color`, `grain`, and `scale` with `paper`. |
| `Material.marble(color?, vein?, contrast?, scale?)` | Softly veined stone (`color` and `vein` default to `light1` and `light5`; `contrast` in `0..1`, default `0.35`; `scale` in `0.01..100`). |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | Overlapping ink-stroke bundles drawn over the box's `fill` (defaults: `50` strokes per 100pt, `0.45pt` wide, around `45deg`; `roughness` in `0..1`; `crosshatch=false` keeps one main direction). |
| `Material.shader(shader)` | Evaluates a [2D pixel shader](shaders.md#2d-pixel-shaders) (`ShaderContext -> Color`) across the box surface, updating live when bound `sig` arguments change. |

### Paper, eggshell, and hatches

Surface finishes stay anchored to their `Box` as it translates or rotates:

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

## GPU pixel effects

Pass up to eight `Effect` values in `effects=[...]` on an [`Image`](../elements/media.md),
[`Video`](../elements/media.md#video), `Material`-backed `Box`, or whole
[`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry) layer. Effects run in
list order on the GPU and accept live signals:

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

| Effect | Parameters |
| --- | --- |
| `Effect.color_correction(...)` | `exposure` (stops, default `0`), `gamma` (`1`), `temperature`, `tint`, `brightness`, `contrast`, `hue` (`Angle`, `0deg`), `saturation` (`1`), `value` (`1`). |
| `Effect.invert(amount=1)` | Blends toward inverted RGB channels (`0..1`). |
| `Effect.posterize(levels=6)` | Quantizes color channels into discrete bands. |
| `Effect.duotone(shadow, highlight)` | Maps luminance between two `Color` endpoints. |
| `Effect.threshold(threshold=0.5, low, high)` | Splits pixels at a luminance cutoff into `low` and `high` colors. |
| `Effect.channel_mixer(red, green, blue)` | Remaps RGB output channels from 3-element `[r, g, b]` weight lists. |
