# Image and Video

Use `<Image>` to display bitmaps, SVGs, or procedural
[Textures](../types/textures.md), and `<Video>` to layer video clips in a
scene. Both support rounded clipping, `fit` modes, and per-layer GPU `Effect`s.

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

[Flower clip from MDN](https://github.com/mdn/shared-assets/tree/main/videos) and [bumblebee clip by Роман Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Image

Pass a `Texture`, a local image path, or an HTTPS URL to `src`. `<Image>`
supports all [bitmap formats decoded by `Texture`](../types/textures.md#creating-and-loading-textures)
as well as SVG paths and URLs.

- Set one dimension (`width` or `height`) to preserve aspect ratio, or set both
  with `fit="cover"` for a centered crop.
- Rounding (`radius`, `rounded-lg`, `rounded-full`) clips the image itself,
  including textures and SVGs.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

**Animate part of an SVG**

Use a drawable SVG element or group ID without the leading `#`. Set
`part="needle"` to draw just that branch, or `exclude="needle"` to draw
the rest. Both keep the original SVG frame, ancestor transforms, masks and
clips. Rotation uses the center of the image frame. In this [dial](../../img/ebi-dial.svg),
the needle pivots at that center.

```ebi-demo
let dial = "https://raw.githubusercontent.com/soirihiroka/shrimply/main/docs/source/img/ebi-dial.svg"
let hand = <Image src={dial} part="needle" width={180pt} rotation={-125deg}
    x_align={Align.Center} y_align={Align.Center}/>
<Image src={dial} exclude="needle" width={180pt} x_align={Align.Center} y_align={Align.Center}/>
hand.rotate_to(95deg, duration=1.6s, ease="smootherstep")
hand.rotate_to(35deg, duration=1s)
wait(500ms)
```

For a local file, use `Image(src="dial.svg", part="needle")`. Choose one
fixed ID per image. Missing or ambiguous IDs fail during preparation.
Use named groups for artwork with multiple paths. IDs inside definitions
or embedded SVG files are outside the main drawing tree.

To process pixels directly before display, load or create a
[Texture](../types/textures.md), or render procedural textures with a
[GPU function](../functions.md#gpu-functions).

## Video

A `<Video>` clip starts playing when its layer appears.

- `offset` selects the starting timestamp in the source.
- `rate` scales playback speed (`1` is normal speed, `0.5` is half speed).
- `loop=true` repeats the clip; with looping off, the last frame holds for the
  rest of the layer.
- `Video` renders video frames only—add audio separately in Shrimply.
- Use a path relative to the `.ebi` file for local clips. Remote clips in the
  browser require a seekable HTTPS URL with CORS enabled and `Content-Range`
  exposed.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## GPU effects

`effects` runs a list of GPU pixel effects in order after rendering an `Image`,
`Video`, or `Material`-backed `Box`. Apply pixel effects to a whole
[`Scene3D`](scene-3d.md) layer to preserve depth ordering.

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

Available effects include `Effect.color_correction` (`exposure` in stops, `hue`
as an angle, `gamma`/`saturation`/`value` defaulting to `1`), `invert`,
`posterize`, `duotone`, `threshold`, and `channel_mixer`.
