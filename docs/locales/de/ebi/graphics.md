# Farben und Verläufe

Ebi stellt Farben in wahrnehmungsbezogenen und Anzeige-Farbräumen dar und zeichnet Elemente entweder mit einfarbigen `Color`-Werten oder mit mehrstufigen `LinearGradient`-Füllungen.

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

## Farbkonstruktoren

In den folgenden Signaturen steht `Gamut` für `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` akzeptiert Adwaita-Palettennamen (`blue1`–`blue5`, `green1`–`green5`, `yellow1`–`yellow5`, `orange1`–`orange5`, `red1`–`red5`, `purple1`–`purple5`, `brown1`–`brown5`, `light1`–`light5`, `dark1`–`dark5`), CSS-Farbnamen, Hex-Strings wie `"#3584e4"` und `"transparent"`. RGB-Kanäle, Sättigung, Helligkeit, Wert und Alpha liegen im Bereich `0..1`. OKLab-`a`/`b` sind vorzeichenbehaftet, Chroma ist nichtnegativ und Winkel verwenden Einheiten wie `210deg`.

## Farben mischen

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount` ist der Anteil von `other` in `0..1` (`0` gibt `color` zurück, `1` gibt `other` zurück).

| `space` | Interpolation |
| --- | --- |
| `"oklab"` | Wahrnehmungsbezogene Helligkeit und Gegenfarbachsen (Standard). |
| `"oklch"` | Wahrnehmungsbezogene Helligkeit, Chroma und Farbton (`hue` wählt die Bogenrichtung). |
| `"linear-rgb"` | Physikalische RGB-Kanäle im linearen Lichtraum. |
| `"srgb"` | Anzeigekodierte sRGB-Kanäle. |

Bei Ergebnissen außerhalb des Farbumfangs reduziert `gamut="chroma"` das Chroma unter Beibehaltung von Helligkeit und Farbton, `"clip"` begrenzt die RGB-Kanäle und `"error"` schlägt fehl.

## Anpassungen und Umwandlungen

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

- `alpha` (Alias `with_alpha`) akzeptiert `0..1` oder `0%..100%`.
- `with_lightness`, `with_chroma`, `with_hue` und `rotate_hue` arbeiten in OKLCH.
- `over` komponiert im linearen Lichtraum; `luminance` gibt die relative Helligkeit im linearen Lichtraum zurück; `contrast` gibt das Kontrastverhältnis zwischen zwei opaken Farben zurück; `distance` gibt den euklidischen OKLab-Abstand zurück (ohne Alpha).

Wandle ein `Color` mit `color.to_rgb()`, `color.to_hsl()`, `color.to_hsv()`, `color.to_oklab()` oder `color.to_oklch()` in Kanal-Records um.

## Lineare Verläufe

Elemente, die ein `fill` akzeptieren (`Box`, `Text`, `Path`, `Icon`), akzeptieren auch ein `LinearGradient` – entweder über Tag-Hilfsklassen oder über ein explizites `fill={LinearGradient(...)}`.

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

- Übergib entweder zwei Endpunkte (`from` und `to`) oder eine geordnete `stops`-Liste mit `offset` in `0..1` (nicht beides). `0deg` zeigt nach rechts und nimmt im Uhrzeigersinn zu (`90deg` zeigt nach unten).
- Kombiniere bei XML-Tags eine Richtungs-Hilfsklasse (`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` oder `bg-gradient-to-*`) mit `from-COLOR`, optionalem `via-COLOR` und optionalem `to-COLOR`.
- Positioniere Farbstopps mit `from-N%`, `via-N%` und `to-N%` (`from <= via <= to`). Wird `to-COLOR` weggelassen, blendet der Verlauf sanft zu einer transparenten Kopie des vorherigen Stopps aus. Verlaufs-Hilfsklassen und ein explizites `fill=` können nicht auf demselben Tag kombiniert werden.
