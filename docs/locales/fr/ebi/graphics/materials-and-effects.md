# Matériaux et effets

Donnez à une [`Box`](../layout.md) un rendu physique ou procédural avec `material=...`,
ou ajoutez des ajustements de pixels sur GPU après rendu aux couches visuelles avec `effects=[...]`.

## Matériaux de surface

Une `Box` accepte un `Material` en plus de ses attributs de mise en page et de coins
(utilisez `corner_style="continuous"` pour des coins squircle lisses) :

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

| Matériau | Paramètres et comportement |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | Réfracte et floute les tracés précédents de la même couche, avec un bord éclairé et un biseau qui réagissent à la luminosité de l’arrière-plan (`blur` et `refraction` en points ; le canal alpha de `tint` règle l’intensité de la teinte). |
| `Material.paper(color?, grain?, scale?, seed?)` | Fibres fines et léger bruit de gradient (`grain` dans `0..1`, `scale` dans `0.01..100`). Les `seed` entiers se répètent de façon déterministe ; les `seed` fractionnaires effectuent un fondu enchaîné entre motifs voisins. |
| `Material.eggshell(color?, grain?, scale?)` | Fini mat granulé avec une douce variation tonale sous le grain, partageant `color`, `grain` et `scale` avec `paper`. |
| `Material.marble(color?, vein?, contrast?, scale?)` | Pierre doucement veinée (`color` et `vein` valent par défaut `light1` et `light5` ; `contrast` dans `0..1`, par défaut `0.35` ; `scale` dans `0.01..100`). |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | Faisceaux superposés de traits d’encre tracés sur le `fill` de la boîte (par défaut : `50` traits par 100pt, `0.45pt` de large, autour de `45deg` ; `roughness` dans `0..1` ; `crosshatch=false` conserve une seule direction principale). |
| `Material.shader(shader)` | Évalue un [shader de pixels 2D](shaders.md#2d-pixel-shaders) (`ShaderContext -> Color`) sur la surface de la boîte, avec mise à jour en direct lorsque les arguments `sig` liés changent. |

### Papier, coquille d’œuf et hachures

Les finis de surface restent ancrés à leur `Box` lorsqu’elle se déplace ou tourne :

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

## Effets de pixels sur GPU

Passez jusqu’à huit valeurs `Effect` dans `effects=[...]` sur une [`Image`](../elements/media.md),
une [`Video`](../elements/media.md#video), une `Box` dotée d’un `Material`, ou une couche
[`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry) entière. Les effets s’exécutent
dans l’ordre de la liste sur le GPU et acceptent des signaux en direct :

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

| Effet | Paramètres |
| --- | --- |
| `Effect.color_correction(...)` | `exposure` (diaphragmes, par défaut `0`), `gamma` (`1`), `temperature`, `tint`, `brightness`, `contrast`, `hue` (`Angle`, `0deg`), `saturation` (`1`), `value` (`1`). |
| `Effect.invert(amount=1)` | Mélange vers les canaux RGB inversés (`0..1`). |
| `Effect.posterize(levels=6)` | Quantifie les canaux de couleur en bandes discrètes. |
| `Effect.duotone(shadow, highlight)` | Projette la luminance entre deux extrémités `Color`. |
| `Effect.threshold(threshold=0.5, low, high)` | Sépare les pixels selon un seuil de luminance entre les couleurs `low` et `high`. |
| `Effect.channel_mixer(red, green, blue)` | Remappe les canaux de sortie RGB à partir de listes de poids à 3 éléments `[r, g, b]`. |
