# Imagem e Vídeo

Use `<Image>` para exibir bitmaps, SVGs, [texturas](../graphics/textures.md) procedurais ou [shaders de pixel 2D](../graphics/shaders.md#2d-pixel-shaders), `<Video>` para sobrepor clipes de vídeo dentro de uma cena e `<QrCode>` para renderizar códigos QR ISO/IEC 18004 escaneáveis. Todos os três oferecem suporte a recorte arredondado, modos `fit` e [efeitos `Effect` de pixel na GPU](../graphics/materials-and-effects.md#gpu-pixel-effects) por camada.

```ebi-demo-open
let flowers = "https://cdn.jsdelivr.net/gh/mdn/shared-assets@bce59dcddb61940e27bb690b1298b1b311a4a7cf/videos/flower.mp4"
let insect = "https://upload.wikimedia.org/wikipedia/commons/0/04/Bumblebee_on_flowers.webm"
let speed: Number<0.25, 3, 0.05> = reflect(1, label="Playback speed")
mut intro = 0.0
mut split = 0.0
mut expand = 0.0
mut outro = 0.0

fn monochrome(amount: Number, red: Number, green: Number, blue: Number): List<Effect> {
    let luma = [0.2126, 0.7152, 0.0722] * amount
    let color = 1.0 - amount
    return amount == 0.0 ? [] : [Effect.channel_mixer(red=[color, 0, 0] + red * luma,
        green=[0, color, 0] + green * luma, blue=[0, 0, color] + blue * luma)]
}

let left = <Video src={flowers} width={100% - 52% * split} height={100% - 18% * split}
    position={[-25% * split, 0%]} radius={18pt * split} opacity={intro * (1.0 - expand)}
    effects={monochrome(split, 0.98, 0.67, 0.36)} fit="cover" offset={500ms} rate={speed} loop={true}/>
let right = <Video src={insect} width={48% + 52% * expand} height={82% + 18% * expand}
    position={[(76% - 51% * split) * (1.0 - expand), 0%]} radius={18pt * (1.0 - expand)} opacity={1.0 - outro}
    effects={monochrome(1.0 - expand, 0.35, 0.85, 0.98)} fit="cover" rate={speed} loop={true}/>

left
animate(intro, to=1.0, duration=650ms, ease="smootherstep")
wait(450ms)
right
animate(split, to=1.0, duration=1.2s, ease="spring")
wait(900ms)
animate(expand, to=1.0, duration=1.3s, ease="spring")
wait(700ms)
animate(outro, to=1.0, duration=650ms, ease="smootherstep")
wait(300ms)
```

[Clipe de flor da MDN](https://github.com/mdn/shared-assets/tree/main/videos) e [clipe de mamangaba por Роман Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Imagem

Passe uma `Texture`, `ShaderTexture(...)`, um caminho relativo ao arquivo `.ebi` ou uma URL HTTPS para `src`. `<Image>` aceita todos os [formatos de bitmap decodificados por `Texture`](../graphics/textures.md#creating-and-loading-textures), além de arquivos e URLs SVG.

- Defina `width` ou `height` para preservar a proporção, ou defina ambos com `fit="cover"` para um corte centralizado.
- O arredondamento de cantos (`radius`, `rounded-lg`, `rounded-full`) recorta igualmente texturas, bitmaps e SVGs.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### Animar parte de um SVG

Selecione o `id` de um elemento ou grupo SVG desenhável (sem `#`) usando `part="needle"` para renderizar apenas essa subárvore e `exclude="needle"` para renderizar todo o restante. Ambas as camadas preservam o viewBox do SVG, as transformações ancestrais, máscaras e recortes, e giram em torno do centro do quadro da imagem (como neste [SVG de mostrador](../../img/ebi-dial.svg)):

```ebi-demo-open
let dial = "https://raw.githubusercontent.com/soirihiroka/shrimply/main/docs/source/img/ebi-dial.svg"
let hand = <Image src={dial} part="needle" width={180pt} rotation={-125deg}
    x_align={Align.Center} y_align={Align.Center}/>
<Image src={dial} exclude="needle" width={180pt} x_align={Align.Center} y_align={Align.Center}/>
hand.rotate_to(95deg, duration=1.6s, ease="smootherstep")
hand.rotate_to(35deg, duration=900ms)
wait(400ms)
hand.rotate_to(-125deg, duration=900ms, ease="smootherstep")
```

Cada `<Image>` seleciona no máximo um `id` único na árvore principal de desenho (IDs dentro de `<defs>` ou IDs ausentes/duplicados falham no momento da preparação).

## Vídeo

Uma camada `<Video>` começa a reproduzir quando é montada na linha do tempo:

- `offset` escolhe o carimbo de tempo inicial na mídia de origem.
- `rate` ajusta a velocidade de reprodução (`1` é a velocidade normal, `0.5` é metade da velocidade).
- `loop=true` repete continuamente; quando `false`, o último quadro permanece fixo.
- `<Video>` renderiza apenas quadros visuais; coloque a trilha sonora em uma faixa de áudio no Shrimply.
- Clipes remotos no navegador exigem uma URL HTTPS com suporte a busca (seekable), CORS habilitado e `Content-Range` exposto.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

**Inochi2D**

Coloque um `.inp` ou `.inx` local ao lado do arquivo Ebi. Use os nomes exatos de parâmetro e nó de física do seu rig. O exemplo a seguir gira a cabeça, libera todos os controladores de física e depois os reinicia.

```ebi
let avatar = <Inochi2D src="Aka.inx" width={480pt} height={480pt}
    keys={[
        {at: 0s, name: "Head:: Yaw-Pitch", x: -0.7, y: 0},
        {at: 1s, name: "Head:: Yaw-Pitch", x: 0.7, y: 0}
    ]}
    switches={[
        {at: 800ms, node: "*", enabled: false},
        {at: 1500ms, node: "*", enabled: true}
    ]} />
Animation(children=[avatar])
wait(2s)
```

Os tempos seguem o relógio de reprodução do elemento. Os valores usam os intervalos de parâmetros do rig. Defina `y` como zero para um parâmetro unidimensional. Cada faixa interpola linearmente a partir do padrão e mantém sua última chave. A física começa ativada, a menos que você defina `physics={false}`. Substitua `*` por um nome de controlador para controlar apenas esse controlador. A última alternância aplicável prevalece. Enquanto desativado, um controlador deixa seu parâmetro de destino disponível para animação direta.

O renderizador oferece suporte a texturas PNG e TGA, partes, compostos, grupos de malha e física de pêndulo simples. Ele redesenha a malha deformada no tamanho de saída. Animações incorporadas ao modelo e texturas BC7 não são suportadas.

## Código QR

Use `<QrCode>` para posicionar um código QR ISO/IEC 18004 nítido e escaneável diretamente em uma cena, ou [`Texture.qr_code`](../graphics/textures.md#creating-and-loading-textures) para gerá-lo como uma `Texture` para composição, filtros ou materiais 3D.

```ebi-demo-open
mut hue = 220deg
sig accent = Oklch(0.32, 0.14, hue)
let qr = <QrCode data="https://shrimply.dev" ec="H" dark={accent} light="light1"
    width={148pt} rounded-lg x_align={Align.Center} y_align={Align.Center}/>

qr
animate(hue, to=340deg, duration=1.8s, ease="smootherstep")
animate(hue, to=220deg, duration=1.8s, ease="smootherstep")
```

```ebi-signature
QrCode(
    data: String,
    ec: "L" | "M" | "Q" | "H" = "M",
    quiet_zone: Number = 4,
    dark: Color = Color("#000000"),
    light: Color = Color("#ffffff"),
    module_size: Number = 1,
    version?: Number,
    mask?: Number,
    boost_ec: Bool = false,
    fit: "contain" | "fill" | "cover" = "contain"
): Element
```

| `ec` | Capacidade de recuperação | Uso típico |
| --- | --- | --- |
| `"L"` | ~7% | Menor símbolo quando o contraste de impressão/tela é limpo. |
| `"M"` | ~15% (padrão) | Equilíbrio de uso geral entre densidade e resiliência. |
| `"Q"` | ~25% | Maior tolerância a ruído ou telas pequenas. |
| `"H"` | ~30% | Redundância máxima, útil ao sobrepor um emblema ou logotipo central. |

- `quiet_zone` define a largura da borda clara em módulos (padrão `4`, `0` para sem borda).
- `dark` e `light` aceitam qualquer `Color` (ou abreviações de string de cor como `dark="blue5"` e `light="transparent"` em tags XML).
- `module_size` define o tamanho em pixels de cada módulo quadrado (padrão `1`, que escala nitidamente com amostragem por vizinho mais próximo).
- Omita `version` (`1..40`) e `mask` (`0..7`) para dimensionamento mínimo automático e seleção ótima de máscara; passe `boost_ec=true` (ou `boost_ec` isolado em tags) para elevar automaticamente a correção de erros quando ainda couber na versão escolhida.
- `fit` usa `"contain"` por padrão para manter os módulos quadrados em limites não quadrados.
- Todas as opções de QR aceitam sinais reativos e compartilham o cache de `Texture.qr_code`.
