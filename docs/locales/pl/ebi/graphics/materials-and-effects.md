# Materiały i efekty

Nadaj elementowi [`Box`](../layout.md) fizyczne lub proceduralne wykończenie za pomocą `material=...`,
albo dołącz do warstw wizualnych korekty pikseli na GPU po renderowaniu przez `effects=[...]`.

## Materiały powierzchni

`Box` przyjmuje jeden `Material` obok swoich atrybutów układu i narożników
(użyj `corner_style="continuous"`, aby uzyskać gładkie narożniki typu squircle):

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

| Materiał | Parametry i zachowanie |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | Załamuje i rozmywa wcześniejsze rysunki w tej samej warstwie, dodając rozświetloną krawędź i fazowanie reagujące na jasność tła (`blur` i `refraction` w punktach; kanał alfa koloru `tint` określa intensywność zabarwienia). |
| `Material.paper(color?, grain?, scale?, seed?)` | Drobne włókna i subtelny szum gradientowy (`grain` w zakresie `0..1`, `scale` w `0.01..100`). Całkowite wartości `seed` powtarzają się deterministycznie, a ułamkowe płynnie przenikają między sąsiednimi wzorami. |
| `Material.eggshell(color?, grain?, scale?)` | Matowe, drobnoziarniste wykończenie z łagodnym zróżnicowaniem tonalnym pod ziarnem; współdzieli parametry `color`, `grain` i `scale` z `paper`. |
| `Material.marble(color?, vein?, contrast?, scale?)` | Kamień o miękkim użyleniu (`color` i `vein` przyjmują domyślnie `light1` i `light5`; `contrast` w `0..1`, domyślnie `0.35`; `scale` w `0.01..100`). |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | Nakładające się wiązki pociągnięć tuszem rysowane na `fill` elementu (domyślnie: `50` pociągnięć na 100pt, szerokość `0.45pt`, kąt ok. `45deg`; `roughness` w `0..1`; `crosshatch=false` zachowuje jeden główny kierunek). |
| `Material.shader(shader)` | Oblicza [shader pikseli 2D](shaders.md#2d-pixel-shaders) (`ShaderContext -> Color`) na powierzchni elementu i aktualizuje się na żywo przy zmianie powiązanych argumentów `sig`. |

### Papier, skorupka jajka i kreskowanie

Wykończenia powierzchni pozostają zakotwiczone do swojego `Box` podczas przesuwania lub obracania:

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

## Efekty pikselowe na GPU

Przekaż do ośmiu wartości `Effect` w `effects=[...]` dla elementu [`Image`](../elements/media.md),
[`Video`](../elements/media.md#video), `Box` z materiałem `Material` lub całej warstwy
[`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry). Efekty uruchamiają się na GPU
w kolejności z listy i akceptują sygnały na żywo:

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

| Efekt | Parametry |
| --- | --- |
| `Effect.color_correction(...)` | `exposure` (stopnie EV, domyślnie `0`), `gamma` (`1`), `temperature`, `tint`, `brightness`, `contrast`, `hue` (`Angle`, `0deg`), `saturation` (`1`), `value` (`1`). |
| `Effect.invert(amount=1)` | Miesza w stronę odwróconych kanałów RGB (`0..1`). |
| `Effect.posterize(levels=6)` | Kwantyzuje kanały kolorów do dyskretnych pasm. |
| `Effect.duotone(shadow, highlight)` | Mapuje luminancję między dwoma krańcami `Color`. |
| `Effect.threshold(threshold=0.5, low, high)` | Dzieli piksele względem progu luminancji na kolory `low` i `high`. |
| `Effect.channel_mixer(red, green, blue)` | Przemapowuje wyjściowe kanały RGB na podstawie 3-elementowych list wag `[r, g, b]`. |
