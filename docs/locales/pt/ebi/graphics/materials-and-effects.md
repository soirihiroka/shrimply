# Materiais e efeitos

Dê a uma [`Box`](../layout.md) um acabamento físico ou procedural com `material=...`,
ou adicione ajustes de pixel pós-renderização na GPU a camadas visuais com `effects=[...]`.

## Materiais de superfície

Uma `Box` aceita um `Material` junto aos seus atributos de layout e cantos
(use `corner_style="continuous"` para cantos squircle suaves):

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

| Material | Parâmetros e comportamento |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | Refrata e desfoca desenhos anteriores na mesma camada, com borda iluminada e chanfro que respondem ao brilho do fundo (`blur` e `refraction` em pontos; o canal alfa de `tint` define a intensidade da coloração). |
| `Material.paper(color?, grain?, scale?, seed?)` | Fibras finas e ruído de gradiente sutil (`grain` em `0..1`, `scale` em `0.01..100`). Valores inteiros de `seed` repetem-se de forma determinística; valores fracionários fazem transição suave entre padrões vizinhos. |
| `Material.eggshell(color?, grain?, scale?)` | Acabamento fosco granulado com suave variação tonal sob a granulação, compartilhando `color`, `grain` e `scale` com `paper`. |
| `Material.marble(color?, vein?, contrast?, scale?)` | Pedra com veios suaves (`color` e `vein` usam por padrão `light1` e `light5`; `contrast` em `0..1`, padrão `0.35`; `scale` em `0.01..100`). |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | Feixes sobrepostos de traços de tinta desenhados sobre o `fill` da caixa (padrões: `50` traços por 100pt, `0.45pt` de largura, em torno de `45deg`; `roughness` em `0..1`; `crosshatch=false` mantém apenas uma direção principal). |
| `Material.shader(shader)` | Avalia um [shader de pixel 2D](shaders.md#2d-pixel-shaders) (`ShaderContext -> Color`) na superfície da caixa, atualizando em tempo real quando argumentos `sig` vinculados mudam. |

### Papel, casca de ovo e hachuras

Os acabamentos de superfície permanecem ancorados à sua `Box` enquanto ela se desloca ou rotaciona:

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

## Efeitos de pixel na GPU

Passe até oito valores `Effect` em `effects=[...]` em uma [`Image`](../elements/media.md),
um [`Video`](../elements/media.md#video), uma `Box` com `Material` ou toda uma camada
[`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry). Os efeitos executam na ordem
da lista na GPU e aceitam sinais ao vivo:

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

| Efeito | Parâmetros |
| --- | --- |
| `Effect.color_correction(...)` | `exposure` (pontos EV, padrão `0`), `gamma` (`1`), `temperature`, `tint`, `brightness`, `contrast`, `hue` (`Angle`, `0deg`), `saturation` (`1`), `value` (`1`). |
| `Effect.invert(amount=1)` | Mistura em direção aos canais RGB invertidos (`0..1`). |
| `Effect.posterize(levels=6)` | Quantiza os canais de cor em faixas discretas. |
| `Effect.duotone(shadow, highlight)` | Mapeia a luminância entre dois extremos `Color`. |
| `Effect.threshold(threshold=0.5, low, high)` | Divide os pixels em um limiar de luminância nas cores `low` e `high`. |
| `Effect.channel_mixer(red, green, blue)` | Remapeia os canais de saída RGB a partir de listas de pesos de 3 elementos `[r, g, b]`. |
