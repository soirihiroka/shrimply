# Colores y degradados

Ebi representa los colores en espacios de color perceptuales y de pantalla, y pinta los elementos con valores sólidos `Color` o con rellenos `LinearGradient` de múltiples paradas.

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

## Constructores de color

En las signaturas siguientes, `Gamut` representa `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` acepta nombres de la paleta Adwaita (`blue1`–`blue5`, `green1`–`green5`, `yellow1`–`yellow5`, `orange1`–`orange5`, `red1`–`red5`, `purple1`–`purple5`, `brown1`–`brown5`, `light1`–`light5`, `dark1`–`dark5`), nombres de color CSS, cadenas hexadecimales como `"#3584e4"` y `"transparent"`. Los canales RGB, la saturación, la luminosidad, el valor y el alfa están en `0..1`. Los valores `a`/`b` de OKLab llevan signo, el croma no es negativo y los ángulos usan unidades como `210deg`.

## Mezcla de colores

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount` es la proporción de `other` en `0..1` (`0` devuelve `color`, `1` devuelve `other`).

| `space` | Interpolación |
| --- | --- |
| `"oklab"` | Luminosidad perceptual y ejes oponentes (valor predeterminado). |
| `"oklch"` | Luminosidad perceptual, croma y tono (`hue` elige la dirección del arco). |
| `"linear-rgb"` | Canales RGB físicos en luz lineal. |
| `"srgb"` | Canales sRGB codificados para pantalla. |

Para resultados fuera de gama, `gamut="chroma"` reduce el croma preservando la luminosidad y el tono, `"clip"` recorta los canales RGB y `"error"` falla.

## Ajustes y conversiones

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

- `alpha` (alias `with_alpha`) acepta `0..1` o `0%..100%`.
- `with_lightness`, `with_chroma`, `with_hue` y `rotate_hue` operan en OKLCH.
- `over` compone en luz lineal; `luminance` devuelve el brillo relativo en luz lineal; `contrast` devuelve la relación de contraste entre dos colores opacos; `distance` devuelve la distancia euclidiana en OKLab (ignorando el alfa).

Convierte un `Color` en registros de canales con `color.to_rgb()`, `color.to_hsl()`, `color.to_hsv()`, `color.to_oklab()` o `color.to_oklch()`.

## Degradados lineales

Los elementos que aceptan `fill` (`Box`, `Text`, `Path`, `Icon`) también aceptan un `LinearGradient`, ya sea mediante utilidades de etiqueta o con un `fill={LinearGradient(...)}` explícito.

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

- Pasa dos extremos (`from` y `to`) o una lista ordenada `stops` con `offset` en `0..1` (no ambos). `0deg` apunta hacia la derecha y aumenta en sentido horario (`90deg` apunta hacia abajo).
- En etiquetas XML, combina una utilidad de dirección (`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` o `bg-gradient-to-*`) con `from-COLOR`, un `via-COLOR` opcional y un `to-COLOR` opcional.
- Posiciona las paradas con `from-N%`, `via-N%` y `to-N%` (`from <= via <= to`). Si omites `to-COLOR`, el degradado se desvanece suavemente hacia una copia transparente de la parada anterior. Las utilidades de degradado y un `fill=` explícito no se pueden combinar en la misma etiqueta.
