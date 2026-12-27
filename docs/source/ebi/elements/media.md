# Image and Video

Use `<Image>` to display bitmaps, SVGs, procedural
[Textures](../graphics/textures.md), or [2D pixel shaders](../graphics/shaders.md#2d-pixel-shaders),
`<Video>` to layer video clips inside a scene, and `<QrCode>` to render
scannable ISO/IEC 18004 QR codes. All three support rounded clipping, `fit`
modes, and per-layer
[GPU pixel `Effect`s](../graphics/materials-and-effects.md#gpu-pixel-effects).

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

[Flower clip from MDN](https://github.com/mdn/shared-assets/tree/main/videos) and
[bumblebee clip by Роман Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Image

Pass a `Texture`, `ShaderTexture(...)`, a path relative to the `.ebi` file, or
an HTTPS URL to `src`. `<Image>` accepts all
[bitmap formats decoded by `Texture`](../graphics/textures.md#creating-and-loading-textures)
plus SVG files and URLs.

- Set either `width` or `height` to preserve aspect ratio, or set both with
  `fit="cover"` for a centered crop.
- Corner rounding (`radius`, `rounded-lg`, `rounded-full`) clips textures,
  bitmaps, and SVGs alike.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### Animate part of an SVG

Target a drawable SVG element or group `id` (without `#`) using `part="needle"`
to render only that subtree and `exclude="needle"` to render everything else.
Both layers preserve the SVG's viewBox, ancestor transforms, masks, and clips,
and rotate around the image frame's center (as in this
[dial SVG](../../img/ebi-dial.svg)):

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

Each `<Image>` selects at most one unique `id` in the main drawing tree (IDs
inside `<defs>` or missing/duplicate IDs fail at preparation time).

## Video

A `<Video>` layer starts playing when it mounts on the timeline:

- `offset` chooses the starting timestamp in the source media.
- `rate` scales playback speed (`1` is normal speed, `0.5` is half speed).
- `loop=true` repeats continuously; when `false`, the final frame holds.
- `<Video>` renders visual frames only; place soundtrack audio on an audio track
  in Shrimply.
- Remote clips in the browser require a seekable HTTPS URL with CORS enabled and
  `Content-Range` exposed.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

**Inochi2D**

Place a local `.inp` or `.inx` beside the Ebi file. Use the exact parameter
and physics node names from your rig. The following example turns the head,
releases all physics drivers, then restarts them.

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

Times follow the element's playback clock. Values use the rig's parameter
ranges. Set `y` to zero for a one-dimensional parameter. Each track interpolates
linearly from its default and holds its last key. Physics starts enabled unless
you set `physics={false}`. Replace `*` with a driver name to control just that
driver. The last applicable switch wins. While disabled, a driver leaves its
target parameter available for direct animation.

The renderer supports PNG and TGA textures, parts, composites, mesh groups
and simple pendulum physics. It redraws the deformed mesh at the output size.
Embedded model animations and BC7 textures are unsupported.

## QR Code

Use `<QrCode>` to place a crisp, scannable ISO/IEC 18004 QR code directly in a
scene, or [`Texture.qr_code`](../graphics/textures.md#creating-and-loading-textures)
to generate one as a `Texture` for compositing, filters, or 3D materials.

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

| `ec` | Recovery capacity | Typical use |
| --- | --- | --- |
| `"L"` | ~7% | Smallest symbol when print/display contrast is clean. |
| `"M"` | ~15% (default) | General-purpose balance of density and resilience. |
| `"Q"` | ~25% | Higher tolerance for noise or small screen sizes. |
| `"H"` | ~30% | Maximum redundancy, useful when overlaying a center badge or logo. |

- `quiet_zone` sets the light border width in modules (default `4`, `0` for
  borderless).
- `dark` and `light` accept any `Color` (or color string shorthand such as
  `dark="blue5"` and `light="transparent"` in XML tags).
- `module_size` sets the pixel size of each square module (default `1`, which
  scales crisply with nearest-neighbor sampling).
- Omit `version` (`1..40`) and `mask` (`0..7`) for automatic minimal sizing and
  optimal mask selection; pass `boost_ec=true` (or bare `boost_ec` in tags) to
  automatically upgrade error correction when it still fits in the chosen version.
- `fit` defaults to `"contain"` so modules stay square inside non-square bounds.
- All QR options accept reactive signals and share the `Texture.qr_code` cache.
