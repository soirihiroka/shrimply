# Colors and Gradients

Ebi represents colors in perceptual and display color spaces and paints elements
with either solid `Color` values or multi-stop `LinearGradient` fills.

```ebi-demo-open
mut amount = 0
let warm = Color("orange3")
let cool = Color("blue3")
sig sample = warm.mix(other=cool, amount=amount, space="oklch")
bg(sample.with_lightness(0.25))

<Box w-full flex-row justify-center gap-12 y_align={Align.Center}>
    <Box w-76 h-76 rounded-lg fill={warm}/>
    <Box w-124 h-76 rounded-lg fill={sample}/>
    <Box w-76 h-76 rounded-lg fill={cool}/>
</Box>
animate(amount, to=1, duration=1.8s, ease="smootherstep")
animate(amount, to=0, duration=1.8s, ease="smootherstep")
```


## Color constructors

In signatures below, `Gamut` stands for `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` accepts Adwaita palette names (`blue1`–`blue5`, `green1`–`green5`,
`yellow1`–`yellow5`, `orange1`–`orange5`, `red1`–`red5`, `purple1`–`purple5`,
`brown1`–`brown5`, `light1`–`light5`, `dark1`–`dark5`), CSS color names, hex
strings such as `"#3584e4"`, and `"transparent"`. RGB channels, saturation,
lightness, value, and alpha are in `0..1`. OKLab `a`/`b` are signed, chroma is
nonnegative, and angles use units such as `210deg`.

## Mixing colors

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount` is the share of `other` in `0..1` (`0` returns `color`, `1` returns
`other`).

| `space` | Interpolation |
| --- | --- |
| `"oklab"` | Perceptual lightness and opponent axes (default). |
| `"oklch"` | Perceptual lightness, chroma, and hue (`hue` chooses the arc direction). |
| `"linear-rgb"` | Physical linear-light RGB channels. |
| `"srgb"` | Display-encoded sRGB channels. |

For out-of-gamut results, `gamut="chroma"` reduces chroma while preserving
lightness and hue, `"clip"` clamps RGB channels, and `"error"` fails.

## Adjustments and conversions

```ebi-signature
color.alpha(alpha: Number | Percent): Color
color.with_lightness(lightness: Number, gamut: Gamut = "chroma"): Color
color.with_chroma(chroma: Number, gamut: Gamut = "chroma"): Color
color.with_hue(hue: Angle, gamut: Gamut = "chroma"): Color
color.rotate_hue(angle: Angle, gamut: Gamut = "chroma"): Color
color.over(background: Color): Color
color.luminance(): Number
color.contrast(other: Color): Number
color.distance(other: Color): Number
```

- `alpha` (alias `with_alpha`) accepts `0..1` or `0%..100%`.
- `with_lightness`, `with_chroma`, `with_hue`, and `rotate_hue` operate in OKLCH.
- `over` composites in linear light; `luminance` returns relative linear-light
  brightness; `contrast` returns the contrast ratio between two opaque colors;
  `distance` returns Euclidean OKLab distance (ignoring alpha).

Convert a `Color` into channel records with `color.to_rgb()`, `color.to_hsl()`,
`color.to_hsv()`, `color.to_oklab()`, or `color.to_oklch()`.

## Linear gradients

Elements that accept a `fill` (`Box`, `Text`, `Path`, `Icon`) also accept a
`LinearGradient`, either via tag utilities or an explicit `fill={LinearGradient(...)}`.

```ebi-demo-open
mut angle = 25deg
sig animated = LinearGradient(
    angle=angle,
    stops=[
        {offset=0, color=Color("blue3")},
        {offset=0.55, color=Color("purple3")},
        {offset=1, color=Color("orange3")},
    ],
)

<Box w-94% flex-row gap-10 justify-center items-center x_align={Align.Center} y_align={Align.Center}>
    <Box flex-1 h-112 rounded-xl bg-linear-to-br from-purple3 via-blue3 via-35% to-green3
        flex-col items-center justify-center>
        <Text text-sm font_weight={650}>Utilities</Text>
    </Box>
    <Box flex-1 h-112 rounded-xl fill={animated}
        flex-col items-center justify-center>
        <Text text-sm font_weight={650}>Animated stops</Text>
    </Box>
    <Box flex-1 h-112 rounded-xl bg-linear-to-r from-orange3
        flex-col items-center justify-center border border-dark2>
        <Text text-sm font_weight={650}>Fade out</Text>
    </Box>
</Box>

animate(angle, to=385deg, duration=3.2s, ease="linear")
```

```ebi-signature
LinearGradient(
    from?: Color,
    to?: Color,
    angle: Angle = 0deg,
    stops?: List<{offset: Number, color: Color}>
): LinearGradient
```

- Pass either two endpoints (`from` and `to`) or an ordered `stops` list with
  `offset` in `0..1` (not both). `0deg` points right and increases clockwise
  (`90deg` points down).
- On XML tags, combine one direction utility (`bg-linear-to-{r,br,b,bl,l,tl,t,tr}`
  or `bg-gradient-to-*`) with `from-COLOR`, optional `via-COLOR`, and optional
  `to-COLOR`.
- Position stops with `from-N%`, `via-N%`, and `to-N%` (`from <= via <= to`).
  Omitting `to-COLOR` fades smoothly to a transparent copy of the preceding stop.
  Gradient utilities and an explicit `fill=` cannot be combined on the same tag.
