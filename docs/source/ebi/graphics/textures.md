# Textures

`Texture` is an immutable 2D pixel buffer you can create from code, load from a
local path or URL, generate from a QR code, synthesize on the GPU with a
[GPU shader](shaders.md#2d-pixel-shaders), process reactively with signals,
and display in an [`Image`](../elements/media.md) element.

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


## Creating and loading textures

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
Texture.qr_code(data: String, ec: "L" | "M" | "Q" | "H" = "M", quiet_zone: Number = 4, dark: Color = Color("#000000"), light: Color = Color("#ffffff"), module_size: Number = 1, version?: Number, mask?: Number, boost_ec: Bool = false): Texture
```

`read<Texture>` accepts either a path relative to the `.ebi` file (such as
`"images/earth.jpg"`) or an HTTPS URL (in the browser, the server must allow
CORS). Supported bitmap formats: PNG, JPEG, AVIF, WebP, HEIF/HEIC, JPEG XL, GIF, BMP,
TIFF, ICO, Radiance HDR, OpenEXR, DDS, Netpbm (PBM, PGM, PPM, PAM), Farbfeld,
and TGA. Animated images load their default or first frame.

Pass `pixels` in row-major order or `fill` for a solid color (transparent by default).

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

`Texture.qr_code` encodes UTF-8 text into a standard ISO/IEC 18004 QR code
`Texture`. Choose `ec` (`"L"`, `"M"`, `"Q"`, or `"H"`), `quiet_zone` border
modules (default `4`), `dark`/`light` colors, optional fixed `version` (`1..40`)
and `mask` (`0..7`), and `boost_ec`. At the default `module_size=1`, each pixel
is one QR module—so `.size()` and `.pixel([x, y])` read modules directly and
`<Image>` / [`<QrCode>`](../elements/media.md#qr-code) scale it crisply. Increase
`module_size` when compositing a center badge or applying pixel filters:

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

## Geometry and filters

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

Coordinates are in pixels. `crop` and `pixel` require nonnegative integers,
`pad` centers by default, rotation is clockwise, and filtering processes alpha
in linear light.

`sample` uses normalized coordinates with `[0, 0]` at the top left and
bilinearly interpolates straight-alpha linear RGBA. HDR images can return RGB
values above 1. Set `repeat_x=true` to wrap across a panorama's seam. The
vertical coordinate clamps to the edge. Bind textures as parameters to a
[mesh fragment shader](shaders.md#3d-mesh-shaders) to sample them
on the GPU. A fragment function can use up to four distinct textures.

Pass a signal to animate filter parameters over time:

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## Color, masks, and compositing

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

- Factors are nonnegative (`1` leaves the channel unchanged).
- `blend` requires equal dimensions and uses the same spaces as
  [`Color.mix`](../graphics.md#mixing-colors).
- `mask` multiplies alpha using a same-size mask texture (`channel="alpha"` or
  `"luma"`), `with_alpha` replaces alpha, and `cutout` produces binary alpha.
- `composite` overlays a texture of any size at a signed pixel offset and clips
  it to the base bounds.
- `draw` bakes a 2D `Element` snapshot with Ebi's WebGPU renderer (use bitmaps
  or Ebi shapes rather than SVGs, and give `ShaderTexture` an explicit `size`):

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

All `Texture` methods return immutable values and accept signals. For
displaying images, SVGs, videos, `<QrCode>` elements, and per-layer GPU
`Effect`s, see [Image and Video](../elements/media.md).
