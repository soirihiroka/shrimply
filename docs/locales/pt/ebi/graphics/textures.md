# Texturas

`Texture` é um buffer de pixels 2D imutável que você pode criar a partir de
código, carregar de um caminho local ou URL, gerar a partir de um código QR,
sintetizar na GPU com um [shader de GPU](shaders.md#2d-pixel-shaders), processar
reativamente com sinais e exibir em um elemento [`Image`](../elements/media.md).

```ebi-demo-open
let tile = Texture(size=[2,2], pixels=[Color("blue5"), Color("orange3"), Color("orange3"), Color("blue5")])
let texture = tile.resize(size=[24,24], filter="nearest").tile(size=[72,72])
mut hue = 0deg
sig processed = texture.hue(hue)
<Image src={texture} width={124pt} position={[-90pt,0pt]}/>
<Image src={processed} width={124pt} position={[90pt,0pt]}/>
animate(hue, to=120deg, duration=1.6s, ease="smootherstep")
animate(hue, to=0deg, duration=1.6s, ease="smootherstep")
```


## Criando e carregando texturas

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
Texture.qr_code(data: String, ec: "L" | "M" | "Q" | "H" = "M", quiet_zone: Number = 4, dark: Color = Color("#000000"), light: Color = Color("#ffffff"), module_size: Number = 1, version?: Number, mask?: Number, boost_ec: Bool = false): Texture
```

`read<Texture>` aceita um caminho relativo ao arquivo `.ebi` (como
`"images/earth.jpg"`) ou uma URL HTTPS (no navegador, o servidor deve permitir
CORS). Formatos de bitmap suportados: PNG, JPEG, AVIF, WebP, HEIF/HEIC, JPEG XL, GIF,
BMP, TIFF, ICO, Radiance HDR, OpenEXR, DDS, Netpbm (PBM, PGM, PPM, PAM),
Farbfeld e TGA. Imagens animadas carregam seu quadro padrão ou primeiro quadro.

Passe `pixels` em ordem de linhas (*row-major*) ou `fill` para
uma cor sólida (transparente por padrão).

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

`Texture.qr_code` codifica texto UTF-8 em uma `Texture` de código QR
ISO/IEC 18004 padrão. Escolha `ec` (`"L"`, `"M"`, `"Q"` ou `"H"`), módulos de borda
`quiet_zone` (padrão `4`), cores `dark`/`light`, `version` (`1..40`) e `mask`
(`0..7`) fixos opcionais e `boost_ec`. Com o padrão `module_size=1`, cada pixel
é um módulo QR — assim `.size()` e `.pixel([x, y])` leem os módulos diretamente
e `<Image>` / [`<QrCode>`](../elements/media.md#qr-code) escalam o código
nitidamente. Aumente `module_size` ao compor um emblema central ou aplicar
filtros de pixel:

```ebi
let qr = Texture.qr_code(
    "https://shrimply.dev",
    ec="H",
    dark=Color("#111111"),
    light=Color("#ffffff"),
    module_size=8,
)
let [w, h] = qr.size()
let badge = Texture(size=[40, 40], fill=Color("blue3"))
<Image src={qr.composite(over=badge, at=[(w - 40) / 2, (h - 40) / 2])} width={160pt} rounded-lg/>
```

## Geometria e filtros

```ebi-signature
texture.size(): List<Number, 2>
texture.pixel(at: List<Number, 2>): Color
texture.sample(uv: List<Number, 2>, repeat_x: Bool = false): List<Number, 4>
texture.crop(min: List<Number, 2>, size: List<Number, 2>): Texture
texture.resize(size: List<Number, 2>, filter: "nearest" | "triangle" | "catmull-rom" | "gaussian" | "lanczos3" = "lanczos3"): Texture
texture.flip(axes: "x" | "y" | "xy" = "x"): Texture
texture.rotate(angle: Angle = 90deg, expand: Bool = true, filter: "nearest" | "triangle" = "triangle", fill: Color = Color("transparent")): Texture
texture.pad(size: List<Number, 2>, at?: List<Number, 2>, fill: Color = Color("transparent")): Texture
texture.tile(size: List<Number, 2>): Texture
texture.blur(radius: Number = 2): Texture
texture.sharpen(radius: Number = 2, amount: Number = 1, threshold: Number = 0): Texture
```

As coordenadas são em pixels. `crop` e `pixel` exigem inteiros não negativos,
`pad` centraliza por padrão, a rotação é no sentido horário e a filtragem
processa o alfa em luz linear.

`sample` usa coordenadas normalizadas com `[0, 0]` no canto superior esquerdo e
interpola bilinearmente em RGBA linear com alfa direto (*straight-alpha*).
Imagens HDR podem retornar valores RGB acima de 1. Defina `repeat_x=true` para
repetir continuamente ao longo da emenda de um panorama. A coordenada vertical é
limitada às bordas. Vincule texturas como parâmetros a um
[shader de fragmento de malha](shaders.md#3d-mesh-shaders) para
amostrá-las na GPU. Uma função de fragmento pode usar até quatro texturas
distintas.

Passe um sinal para animar parâmetros de filtro ao longo do tempo:

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## Cor, máscaras e composição

```ebi-signature
texture.grayscale(): Texture
texture.invert(): Texture
texture.brightness(factor: Number = 1): Texture
texture.contrast(factor: Number = 1): Texture
texture.saturation(factor: Number = 1): Texture
texture.hue(angle: Angle): Texture
texture.blend(other: Texture, amount: Number = 0.5, space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab"): Texture
texture.composite(over: Texture, at: List<Number, 2> = [0, 0], mode: String = "normal", opacity: Number = 1): Texture
texture.mask(mask: Texture, channel: "alpha" | "luma" = "alpha"): Texture
texture.with_alpha(alpha: Number | Texture, channel: "alpha" | "luma" = "alpha"): Texture
texture.cutout(threshold: Number = 0.5): Texture
texture.draw(content: Element): Texture
```

- Os fatores são não negativos (`1` mantém o canal inalterado).
- `blend` exige dimensões iguais e usa os mesmos espaços que
  [`Color.mix`](../graphics.md#mixing-colors).
- `mask` multiplica o alfa usando uma textura de máscara de mesmo tamanho
  (`channel="alpha"` ou `"luma"`), `with_alpha` substitui o alfa e `cutout`
  produz alfa binário.
- `composite` sobrepõe uma textura de qualquer tamanho em um deslocamento de
  pixel com sinal e a recorta aos limites da base.
- `draw` renderiza um instantâneo de um `Element` 2D com o renderizador WebGPU
  do Ebi (use bitmaps ou formas do Ebi em vez de SVGs e forneça um `size`
  explícito para `ShaderTexture`):

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

Todos os métodos de `Texture` retornam valores imutáveis e aceitam sinais. Para
exibir imagens, SVGs, vídeos, elementos `<QrCode>` e `Effect`s de GPU por camada,
consulte [Imagem e Vídeo](../elements/media.md).
