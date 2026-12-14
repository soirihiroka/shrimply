# Texturen

`Texture` ist ein unveränderlicher 2D-Pixelpuffer, den du aus Code erstellen,
über einen lokalen Pfad oder eine URL laden, mit einer
[GPU-Funktion](../functions.md#gpu-functions) auf der GPU erzeugen, reaktiv
mit Signalen verarbeiten und in einem [`Image`](../elements/media.md)-Element
anzeigen kannst.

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

Beide Bilder teilen sich dieselbe Basistextur, während das `hue`-Signal nur die
rechte Kopie aktualisiert.

## Texturen erstellen und laden

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
```

`read<Texture>` akzeptiert entweder einen Pfad relativ zur `.ebi`-Datei (wie
`"images/earth.jpg"`) oder eine HTTPS-URL (im Browser muss der Server CORS
erlauben). Entfernte Bitmaps teilen sich denselben begrenzten sitzungsweiten
In-Memory-Cache wie andere `read`-Aufrufe.

Unterstützte Bitmap-Formate: PNG, JPEG, AVIF, WebP, HEIF/HEIC, JPEG XL, GIF,
BMP, TIFF, ICO, Radiance HDR, OpenEXR, DDS, Netpbm (PBM, PGM, PPM, PAM),
Farbfeld und TGA. Animierte Bilder laden ihr Standard- oder erstes Einzelbild.

Texturabmessungen sind ganzzahlige Pixel bis zu 4096 pro Achse (innerhalb der
Host-Budgets). Übergib `pixels` in zeilenweiser Reihenfolge (Row-Major) oder
`fill` für eine Volltonfarbe (standardmäßig transparent).

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

## Geometrie und Filter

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

Koordinaten werden in Pixeln angegeben. `crop` und `pixel` erfordern
nichtnegative Ganzzahlen, `pad` zentriert standardmäßig, die Drehung erfolgt
im Uhrzeigersinn und Filter verarbeiten Alpha im linearen Lichtraum.

`sample` verwendet normalisierte Koordinaten mit `[0, 0]` oben links und
interpoliert lineares RGBA mit geradem Alpha bilinear. HDR-Bilder können
RGB-Werte über 1 zurückgeben. Setze `repeat_x=true`, um über die Naht eines
Panoramas hinweg umzubrechen. Die vertikale Koordinate wird auf den Rand
begrenzt. Binde Texturen als Parameter an eine
[Mesh-Fragment-Funktion](../elements/scene-3d.md#mesh-shaders), um sie auf der
GPU abzutasten. Eine Fragment-Funktion kann bis zu vier verschiedene Texturen
verwenden.

Übergib ein Signal, um Filterparameter über die Zeit zu animieren:

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## Farbe, Masken und Compositing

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

- Faktoren sind nichtnegativ (`1` lässt den Kanal unverändert).
- `blend` erfordert gleiche Abmessungen und verwendet dieselben Farbräume wie
  [`Color.mix`](colors.md#mix-two-colors).
- `mask` multipliziert Alpha anhand einer gleich großen Maskentextur
  (`channel="alpha"` oder `"luma"`), `with_alpha` ersetzt Alpha und `cutout`
  erzeugt binäres Alpha.
- `composite` überlagert eine Textur beliebiger Größe mit einem
  vorzeichenbehafteten Pixel-Versatz und schneidet sie auf die Basisgrenzen zu.
- `draw` rendert einen 2D-`Element`-Schnappschuss mit Ebis WebGPU-Renderer
  (verwende Bitmaps oder Ebi-Formen statt SVGs und gib `ShaderTexture` eine
  explizite `size`):

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

Alle `Texture`-Methoden geben unveränderliche Werte zurück und akzeptieren
Signale. Informationen zum Anzeigen von Bildern, SVGs, Videos und GPU-`Effect`s
pro Ebene findest du unter [Bild und Video](../elements/media.md).
