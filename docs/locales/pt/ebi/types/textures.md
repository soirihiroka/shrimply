# Texturas

`Texture` é um buffer de pixels 2D imutável que você pode criar a partir de
código, carregar de um caminho local ou URL, gerar na GPU com uma
[função de GPU](../functions.md#gpu-functions), processar reativamente com
sinais e exibir em um elemento [`Image`](../elements/media.md).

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

Ambas as imagens compartilham a mesma textura base enquanto o sinal `hue`
atualiza apenas a cópia à direita.

## Criando e carregando texturas

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
```

`read<Texture>` aceita um caminho relativo ao arquivo `.ebi` (como
`"images/earth.jpg"`) ou uma URL HTTPS (no navegador, o servidor deve permitir
CORS). Bitmaps remotos compartilham o mesmo cache em memória limitado por
sessão que outras chamadas `read`.

Formatos de bitmap suportados: PNG, JPEG, AVIF, WebP, HEIF/HEIC, JPEG XL, GIF,
BMP, TIFF, ICO, Radiance HDR, OpenEXR, DDS, Netpbm (PBM, PGM, PPM, PAM),
Farbfeld e TGA. Imagens animadas carregam seu quadro padrão ou primeiro quadro.

As dimensões da textura são pixels inteiros de até 4096 por eixo (dentro dos
limites do host). Passe `pixels` em ordem de linhas (*row-major*) ou `fill` para
uma cor sólida (transparente por padrão).

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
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
limitada às bordas. Vincule texturas como parâmetros a uma
[função de fragmento de malha](../elements/scene-3d.md#mesh-shaders) para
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
  [`Color.mix`](colors.md#mix-two-colors).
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
exibir imagens, SVGs, vídeos e `Effect`s de GPU por camada, consulte
[Imagem e Vídeo](../elements/media.md).
