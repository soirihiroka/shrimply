# Materialien und Effekte

Verleihe einer [`Box`](../layout.md) mit `material=...` ein physisches oder prozedurales Finish,
oder füge visuellen Ebenen mit `effects=[...]` GPU-Pixelanpassungen nach dem Rendern hinzu.

## Oberflächenmaterialien

Eine `Box` akzeptiert ein `Material` neben ihren Layout- und Eckattributen
(verwende `corner_style="continuous"` für weiche Squircle-Ecken):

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

| Material | Parameter und Verhalten |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | Bricht und zeichnet vorherige Zeichnungen in derselben Ebene weich, mit einer beleuchteten Kante und Fase, die auf die Helligkeit des Hintergrunds reagieren (`blur` und `refraction` in Punkt; der Alpha-Wert von `tint` bestimmt die Tönungsstärke). |
| `Material.paper(color?, grain?, scale?, seed?)` | Feine Fasern und subtiles Verlaufsrauschen (`grain` in `0..1`, `scale` in `0.01..100`). Ganzzahlige `seed`-Werte wiederholen sich deterministisch; gebrochene `seed`-Werte blenden benachbarte Muster weich ineinander über. |
| `Material.eggshell(color?, grain?, scale?)` | Genarbtes, mattes Finish mit sanfter Tonwertvariation unter der Körnung; teilt `color`, `grain` und `scale` mit `paper`. |
| `Material.marble(color?, vein?, contrast?, scale?)` | Sanft geäderter Stein (`color` und `vein` haben standardmäßig `light1` und `light5`; `contrast` in `0..1`, Standard `0.35`; `scale` in `0.01..100`). |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | Überlappende Bündel von Tuschestrichen über dem `fill` der Box (Standardwerte: `50` Striche pro 100pt, `0.45pt` breit, um `45deg`; `roughness` in `0..1`; `crosshatch=false` behält eine Hauptrichtung bei). |
| `Material.shader(shader)` | Wertet einen [2D-Pixel-Shader](shaders.md#2d-pixel-shaders) (`ShaderContext -> Color`) auf der Box-Oberfläche aus und aktualisiert sich live, sobald sich gebundene `sig`-Argumente ändern. |

### Papier, Eierschale und Schraffuren

Oberflächen-Finishes bleiben an ihrer `Box` verankert, wenn sie verschoben oder gedreht wird:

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

## GPU-Pixeleffekte

Übergib bis zu acht `Effect`-Werte in `effects=[...]` an ein [`Image`](../elements/media.md),
[`Video`](../elements/media.md#video), eine `Box` mit `Material` oder eine ganze
[`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry)-Ebene. Effekte laufen in
Listenreihenfolge auf der GPU und akzeptieren Live-Signale:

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

| Effekt | Parameter |
| --- | --- |
| `Effect.color_correction(...)` | `exposure` (Blendenstufen, Standard `0`), `gamma` (`1`), `temperature`, `tint`, `brightness`, `contrast`, `hue` (`Angle`, `0deg`), `saturation` (`1`), `value` (`1`). |
| `Effect.invert(amount=1)` | Mischt zu invertierten RGB-Kanälen (`0..1`). |
| `Effect.posterize(levels=6)` | Quantisiert Farbkanäle in diskrete Bänder. |
| `Effect.duotone(shadow, highlight)` | Bildet die Luminanz zwischen zwei `Color`-Endpunkten ab. |
| `Effect.threshold(threshold=0.5, low, high)` | Teilt Pixel an einem Luminanz-Schwellenwert in die Farben `low` und `high`. |
| `Effect.channel_mixer(red, green, blue)` | Ordnet RGB-Ausgabekanäle über 3-elementige `[r, g, b]`-Gewichtslisten neu zu. |
