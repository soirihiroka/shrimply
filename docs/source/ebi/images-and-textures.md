# Images and textures

```ebi-demo-open
bg(Color("#151922"))
let noise = Noise(seed=42, axes="xy", scale=4, octaves=3).remap(-1, 1, 0, 1)
let texture = Texture(size=[72,72], field=noise, colors=[Color("blue5"), Color("orange3")])
let original = <Image src={texture} width={124pt} position={[-90pt,0pt]}/>
let processed = <Image src={texture.hue(75deg)} width={124pt} position={[90pt,0pt]}/>
<Animation>{original}{processed}</Animation>
processed.rotate_to(18deg, duration=850ms, ease="smootherstep")
processed.rotate_to(-18deg, duration=1.7s, ease="smootherstep")
processed.rotate_to(0deg, duration=850ms, ease="smootherstep")
```

Change the seed, the two palette colors, or the hue adjustment. Both images come from the same texture.

## Load a file

Set `<Image src="./photo.png" width={300pt}/>` to show a file, or pass a `Texture` as the source. Set only one dimension to keep the aspect ratio. Local files reload when saved. SVGs retain their vector shapes.

## Create pixels

```ebi-signature
read<Texture>(path: String): Texture
Texture(
    size: List<Number, 2>, pixels?: List<Color>, fill?: Color,
    field?: Density, colors?: List<Color>, mask?: Density, alpha?: Density,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab"
): Texture
```

`read<Texture>` decodes static PNG/JPEG. Sizes are integer pixels, up to
4096 per axis within host budgets. Choose `pixels` (row-major), `fill`, or
`field` with `colors`; the default is transparent. A field value 0..1
indexes the palette. `mask > 0` keeps a pixel; `alpha` multiplies opacity
by a value clamped to 0..1. See [Colors](colors.md) for interpolation spaces.

## Geometry and filters

Call these methods on a `Texture`:

```ebi-signature
texture.size(): List<Number, 2>
texture.pixel(at: List<Number, 2>): Color
texture.crop(min: List<Number, 2>, size: List<Number, 2>): Texture
texture.resize(size: List<Number, 2>, filter: "nearest" | "triangle" | "catmull-rom" | "gaussian" | "lanczos3" = "lanczos3"): Texture
texture.flip(axes: "x" | "y" | "xy" = "x"): Texture
texture.rotate(angle: Angle = 90deg, expand: Bool = true, filter: "nearest" | "triangle" = "triangle", fill: Color = Color("transparent")): Texture
texture.pad(size: List<Number, 2>, at?: List<Number, 2>, fill: Color = Color("transparent")): Texture
texture.tile(size: List<Number, 2>): Texture
texture.blur(radius: Number = 2): Texture
texture.sharpen(radius: Number = 2, amount: Number = 1, threshold: Number = 0): Texture
```

Coordinates are pixels. `crop`/`pixel` require nonnegative integers;
`pad` centers by default. Rotation is clockwise. Filtering handles alpha in
linear light.

## Color and composition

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

Factors are nonnegative; 1 preserves the original. `blend` requires equal
sizes and uses the same spaces as `Color.mix`. `composite` places an overlay
at a signed pixel offset. `mask` multiplies alpha; `with_alpha` replaces it;
`cutout` makes alpha binary for voxel foliage. `draw` bakes a 2D snapshot
using Skia; SVG inputs are rejected.

All operations return immutable values and accept signals. Pixels are shared
between `Image` and `VoxelMaterial`; voxel texture faces must have equal
sizes and binary alpha. Export through the CLI/editor; Ebi has no save API.
