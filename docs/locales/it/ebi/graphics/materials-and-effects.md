# Materiali ed effetti

Dai a una [`Box`](../layout.md) una finitura fisica o procedurale con `material=...`,
oppure applica regolazioni pixel su GPU post-rendering ai livelli visivi con `effects=[...]`.

## Materiali di superficie

Una `Box` accetta un `Material` insieme ai suoi attributi di layout e degli angoli
(usa `corner_style="continuous"` per angoli squircle morbidi):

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

| Materiale | Parametri e comportamento |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | Rifrange e sfoca i disegni precedenti sullo stesso livello, con un bordo illuminato e uno smusso che reagiscono alla luminosità dello sfondo (`blur` e `refraction` in punti; il canale alfa di `tint` imposta l'intensità della tinta). |
| `Material.paper(color?, grain?, scale?, seed?)` | Fibre sottili e leggero rumore di gradiente (`grain` in `0..1`, `scale` in `0.01..100`). I `seed` interi si ripetono in modo deterministico; i `seed` frazionari effettuano una dissolvenza incrociata tra pattern adiacenti. |
| `Material.eggshell(color?, grain?, scale?)` | Finitura opaca finemente granulata con morbida variazione tonale sotto la grana; condivide `color`, `grain` e `scale` con `paper`. |
| `Material.marble(color?, vein?, contrast?, scale?)` | Pietra dalle venature morbide (`color` e `vein` hanno come valori predefiniti `light1` e `light5`; `contrast` in `0..1`, predefinito `0.35`; `scale` in `0.01..100`). |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | Fasci sovrapposti di tratti d'inchiostro disegnati sopra il `fill` della box (predefiniti: `50` tratti per 100pt, spessore `0.45pt`, intorno a `45deg`; `roughness` in `0..1`; `crosshatch=false` mantiene una sola direzione principale). |
| `Material.shader(shader)` | Valuta uno [shader di pixel 2D](shaders.md#2d-pixel-shaders) (`ShaderContext -> Color`) sulla superficie della box, aggiornandosi dal vivo al variare degli argomenti `sig` associati. |

### Carta, guscio d'uovo e tratteggi

Le finiture di superficie restano ancorate alla propria `Box` quando viene traslata o ruotata:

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

## Effetti pixel su GPU

Passa fino a otto valori `Effect` in `effects=[...]` su un [`Image`](../elements/media.md),
un [`Video`](../elements/media.md#video), una `Box` con `Material`, o un intero livello
[`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry). Gli effetti vengono eseguiti
nell'ordine della lista sulla GPU e accettano segnali dal vivo:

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

| Effetto | Parametri |
| --- | --- |
| `Effect.color_correction(...)` | `exposure` (stop, predefinito `0`), `gamma` (`1`), `temperature`, `tint`, `brightness`, `contrast`, `hue` (`Angle`, `0deg`), `saturation` (`1`), `value` (`1`). |
| `Effect.invert(amount=1)` | Sfuma verso i canali RGB invertiti (`0..1`). |
| `Effect.posterize(levels=6)` | Quantizza i canali colore in bande discrete. |
| `Effect.duotone(shadow, highlight)` | Mappa la luminanza tra due estremi `Color`. |
| `Effect.threshold(threshold=0.5, low, high)` | Divide i pixel a una soglia di luminanza nei colori `low` e `high`. |
| `Effect.channel_mixer(red, green, blue)` | Rimappa i canali di uscita RGB da liste di pesi di 3 elementi `[r, g, b]`. |
