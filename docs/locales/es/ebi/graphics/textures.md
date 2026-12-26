# Texturas

`Texture` es un búfer de píxeles 2D inmutable que puedes crear desde código, cargar
desde una ruta local o URL, generar a partir de un código QR, sintetizar en la GPU
con un [shader de GPU](shaders.md#2d-pixel-shaders), procesar de forma reactiva con
señales y mostrar en un elemento [`Image`](../elements/media.md).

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


## Crear y cargar texturas

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
Texture.qr_code(data: String, ec: "L" | "M" | "Q" | "H" = "M", quiet_zone: Number = 4, dark: Color = Color("#000000"), light: Color = Color("#ffffff"), module_size: Number = 1, version?: Number, mask?: Number, boost_ec: Bool = false): Texture
```

`read<Texture>` acepta una ruta relativa al archivo `.ebi` (como
`"images/earth.jpg"`) o una URL HTTPS (en el navegador, el servidor debe permitir
CORS). Formatos de mapas de bits compatibles: PNG, JPEG, AVIF, WebP, HEIF/HEIC,
JPEG XL, GIF, BMP, TIFF, ICO, Radiance HDR, OpenEXR, DDS, Netpbm (PBM, PGM, PPM,
PAM), Farbfeld y TGA. Las imágenes animadas cargan su fotograma predeterminado o
el primero.

Pasa `pixels` en orden por filas o `fill` para
un color sólido (transparente de forma predeterminada).

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

`Texture.qr_code` codifica texto UTF-8 en una `Texture` de código QR estándar
ISO/IEC 18004. Elige `ec` (`"L"`, `"M"`, `"Q"` o `"H"`), los módulos de borde de
`quiet_zone` (`4` por defecto), los colores `dark`/`light`, opcionalmente valores
fijos de `version` (`1..40`) y `mask` (`0..7`), y `boost_ec`. Con el valor
predeterminado `module_size=1`, cada píxel es un módulo QR, así que `.size()` y
`.pixel([x, y])` leen los módulos directamente y
`<Image>` / [`<QrCode>`](../elements/media.md#qr-code) lo escalan con nitidez.
Aumenta `module_size` al superponer una insignia central o aplicar filtros de
píxeles:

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

## Geometría y filtros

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

Las coordenadas están en píxeles. `crop` y `pixel` requieren enteros no
negativos, `pad` centra de forma predeterminada, la rotación es en sentido
horario y el filtrado procesa el alfa en luz lineal.

`sample` usa coordenadas normalizadas con `[0, 0]` en la esquina superior
izquierda e interpola bilinealmente RGBA lineal con alfa recto. Las imágenes HDR
pueden devolver valores RGB superiores a 1. Establece `repeat_x=true` para
envolver a través de la costura de una panorámica. La coordenada vertical se
recorta en el borde. Vincula texturas como parámetros a un
[shader de fragmento de malla](shaders.md#3d-mesh-shaders) para
muestrearlas en la GPU. Una función de fragmento puede usar hasta cuatro texturas
distintas.

Pasa una señal para animar los parámetros del filtro a lo largo del tiempo:

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## Color, máscaras y composición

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

- Los factores son no negativos (`1` deja el canal sin cambios).
- `blend` requiere dimensiones iguales y usa los mismos espacios que
  [`Color.mix`](../graphics.md#mixing-colors).
- `mask` multiplica el alfa usando una textura de máscara del mismo tamaño
  (`channel="alpha"` o `"luma"`), `with_alpha` reemplaza el alfa y `cutout`
  produce un alfa binario.
- `composite` superpone una textura de cualquier tamaño en un desplazamiento de
  píxeles con signo y la recorta a los límites de la base.
- `draw` hornea una instantánea 2D de `Element` con el renderizador WebGPU de Ebi
  (usa mapas de bits o formas de Ebi en lugar de SVG, y asigna a `ShaderTexture`
  un `size` explícito):

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

Todos los métodos de `Texture` devuelven valores inmutables y aceptan señales.
Para mostrar imágenes, SVG, vídeos, elementos `<QrCode>` y `Effect` de GPU por
capa, consulta [Imagen y vídeo](../elements/media.md).
