# Tekstury

`Texture` to niemutowalny bufor pikseli 2D, który możesz utworzyć z poziomu kodu,
wczytać ze ścieżki lokalnej lub adresu URL, wygenerować z kodu QR, zsyntetyzować
na GPU za pomocą [shadera GPU](shaders.md#2d-pixel-shaders), przetwarzać
reaktywnie za pomocą sygnałów oraz wyświetlać w elemencie
[`Image`](../elements/media.md).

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


## Tworzenie i wczytywanie tekstur

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
Texture.qr_code(data: String, ec: "L" | "M" | "Q" | "H" = "M", quiet_zone: Number = 4, dark: Color = Color("#000000"), light: Color = Color("#ffffff"), module_size: Number = 1, version?: Number, mask?: Number, boost_ec: Bool = false): Texture
```

`read<Texture>` przyjmuje ścieżkę względną względem pliku `.ebi` (np.
`"images/earth.jpg"`) albo adres URL HTTPS (w przeglądarce serwer musi
zezwalać na CORS). Obsługiwane formaty bitmap: PNG, JPEG, AVIF, WebP, HEIF/HEIC, JPEG XL, GIF, BMP,
TIFF, ICO, Radiance HDR, OpenEXR, DDS, Netpbm (PBM, PGM, PPM, PAM), Farbfeld
oraz TGA. Animowane obrazy wczytują swoją domyślną lub pierwszą klatkę.

Przekaż `pixels` w porządku wierszowym lub `fill` dla
jednolitego koloru (domyślnie przezroczystego).

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

`Texture.qr_code` koduje tekst UTF-8 do standardowego kodu QR ISO/IEC 18004 jako
`Texture`. Wybierz `ec` (`"L"`, `"M"`, `"Q"` lub `"H"`), liczbę modułów
marginesu `quiet_zone` (domyślnie `4`), kolory `dark`/`light`, opcjonalną stałą
wersję `version` (`1..40`) i maskę `mask` (`0..7`) oraz `boost_ec`. Przy
domyślnym `module_size=1` każdy piksel odpowiada jednemu modułowi QR — dlatego
`.size()` i `.pixel([x, y])` odczytują moduły bezpośrednio, a `<Image>` i
[`<QrCode>`](../elements/media.md#qr-code) skalują go ostro. Zwiększ
`module_size`, gdy nakładasz plakietkę na środku lub stosujesz filtry
pikselowe:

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

## Geometria i filtry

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

Współrzędne są podawane w pikselach. `crop` i `pixel` wymagają nieujemnych
liczb całkowitych, `pad` domyślnie wyśrodkowuje obraz, obrót odbywa się zgodnie
z ruchem wskazówek zegara, a filtrowanie przetwarza kanał alfa w świetle
liniowym.

`sample` używa znormalizowanych współrzędnych z punktem `[0, 0]` w lewym
górnym rogu i wykonuje interpolację dwuliniową w przestrzeni liniowej RGBA z
prostym kanałem alfa. Obrazy HDR mogą zwracać wartości RGB większe niż 1. Ustaw
`repeat_x=true`, aby zawijać teksturę na szwie panoramy. Współrzędna pionowa
jest przycinana do krawędzi. Powiąż tekstury jako parametry
[shadera fragmentu siatki](shaders.md#3d-mesh-shaders), aby próbkować
je na GPU. Funkcja fragmentu może używać maksymalnie czterech różnych tekstur.

Przekaż sygnał, aby animować parametry filtra w czasie:

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## Kolor, maski i kompozytowanie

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

- Współczynniki są nieujemne (`1` pozostawia kanał bez zmian).
- `blend` wymaga równych wymiarów i używa tych samych przestrzeni co
  [`Color.mix`](../graphics.md#mixing-colors).
- `mask` mnoży kanał alfa przy użyciu tekstury maski o tym samym rozmiarze
  (`channel="alpha"` lub `"luma"`), `with_alpha` zastępuje kanał alfa, a
  `cutout` tworzy binarny kanał alfa.
- `composite` nakłada teksturę o dowolnym rozmiarze z przesunięciem
  pikselowym ze znakiem i przycina ją do granic tekstury bazowej.
- `draw` wypala zrzut elementu `Element` 2D za pomocą renderera WebGPU silnika
  Ebi (używaj bitmap lub kształtów Ebi zamiast plików SVG i nadaj
  `ShaderTexture` jawny rozmiar `size`):

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

Wszystkie metody `Texture` zwracają niemutowalne wartości i akceptują sygnały.
Informacje o wyświetlaniu obrazów, plików SVG, wideo, elementów `<QrCode>` oraz
efektów `Effect` GPU na warstwę znajdziesz w sekcji
[Obraz i wideo](../elements/media.md).
