# Texture

`Texture` è un buffer di pixel 2D immutabile che puoi creare da codice, caricare da un
percorso locale o un URL, generare da un codice QR, sintetizzare sulla GPU con uno
[shader GPU](shaders.md#2d-pixel-shaders), elaborare reattivamente con i segnali
e mostrare in un elemento [`Image`](../elements/media.md).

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


## Creazione e caricamento delle texture

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
Texture.qr_code(data: String, ec: "L" | "M" | "Q" | "H" = "M", quiet_zone: Number = 4, dark: Color = Color("#000000"), light: Color = Color("#ffffff"), module_size: Number = 1, version?: Number, mask?: Number, boost_ec: Bool = false): Texture
```

`read<Texture>` accetta un percorso relativo al file `.ebi` (come
`"images/earth.jpg"`) oppure un URL HTTPS (nel browser, il server deve consentire
CORS). Formati bitmap supportati: PNG, JPEG, AVIF, WebP, HEIF/HEIC, JPEG XL, GIF, BMP,
TIFF, ICO, Radiance HDR, OpenEXR, DDS, Netpbm (PBM, PGM, PPM, PAM), Farbfeld
e TGA. Le immagini animate caricano il fotogramma predefinito o il primo fotogramma.

Passa `pixels` in ordine per righe (row-major) oppure `fill` per un colore uniforme
(trasparente per impostazione predefinita).

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

`Texture.qr_code` codifica testo UTF-8 in una `Texture` con codice QR standard
ISO/IEC 18004. Scegli `ec` (`"L"`, `"M"`, `"Q"` o `"H"`), i moduli di bordo
`quiet_zone` (predefinito `4`), i colori `dark`/`light`, `version` (`1..40`) e
`mask` (`0..7`) fissi opzionali e `boost_ec`. Con il valore predefinito
`module_size=1`, ogni pixel corrisponde a un modulo QR: così `.size()` e
`.pixel([x, y])` leggono direttamente i moduli e `<Image>` /
[`<QrCode>`](../elements/media.md#qr-code) lo scalano in modo nitido. Aumenta
`module_size` quando sovrapponi un badge centrale o applichi filtri sui pixel:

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

## Geometria e filtri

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

Le coordinate sono espresse in pixel. `crop` e `pixel` richiedono numeri interi non negativi,
`pad` centra per impostazione predefinita, la rotazione è in senso orario e il filtraggio elabora il canale alfa
in luce lineare.

`sample` utilizza coordinate normalizzate con `[0, 0]` in alto a sinistra ed
esegue un'interpolazione bilineare su RGBA lineare con canale alfa non premoltiplicato. Le immagini HDR possono restituire
valori RGB superiori a 1. Imposta `repeat_x=true` per avvolgere lungo la giuntura di un panorama. La
coordinata verticale viene bloccata al bordo. Associa le texture come parametri a uno
[shader fragment di mesh](shaders.md#3d-mesh-shaders) per campionarle
sulla GPU. Una funzione fragment può utilizzare fino a quattro texture distinte.

Passa un segnale per animare i parametri dei filtri nel tempo:

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## Colore, maschere e compositing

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

- I fattori sono non negativi (`1` lascia il canale invariato).
- `blend` richiede dimensioni uguali e utilizza gli stessi spazi di
  [`Color.mix`](../graphics.md#mixing-colors).
- `mask` moltiplica il canale alfa utilizzando una texture maschera della stessa dimensione (`channel="alpha"` o
  `"luma"`), `with_alpha` sostituisce l'alfa e `cutout` produce un canale alfa binario.
- `composite` sovrappone una texture di qualsiasi dimensione a un offset in pixel con segno e la ritaglia
  ai limiti della base.
- `draw` esegue il bake di un'istantanea 2D di `Element` con il renderer WebGPU di Ebi (usa bitmap
  o forme di Ebi anziché file SVG e assegna a `ShaderTexture` una `size` esplicita):

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

Tutti i metodi di `Texture` restituiscono valori immutabili e accettano segnali. Per
visualizzare immagini, SVG, video, elementi `<QrCode>` ed effetti GPU (`Effect`)
per livello, consulta [Immagine e video](../elements/media.md).
