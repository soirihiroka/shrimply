# Farben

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

Das mittlere Farbfeld bewegt sich zwischen den beiden festen Farben. Dasselbe
Signal verleiht dem Hintergrund seine Farbe bei geringerer Helligkeit. Ändere
den Mischfarbraum zu `"srgb"` oder `"oklab"` und vergleiche den Mittelpunkt.

## Konstruktoren

In Signaturen steht `Gamut` abkürzend für `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` akzeptiert Adwaita-/CSS-Namen und CSS-Farbstrings wie `"blue3"`,
`"#3584e4"` oder `"transparent"`. RGB, Sättigung, Helligkeit, Wert und Alpha
liegen im Bereich 0..1. OKLab-`a`/`b` sind vorzeichenbehaftet; Chroma ist
nichtnegativ. Winkel verwenden Einheiten wie `210deg`.

## Zwei Farben mischen

Auf einem `Color`-Wert aufrufen:

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount` ist der Anteil von `other`: 0 gibt `color` zurück, 1 gibt `other`
zurück; 0.5 mischt genau zur Hälfte. Der Wert muss zwischen 0 und 1 liegen.

`space` wählt aus, wie die Zwischenfarbe berechnet wird:

| Wert | Bedeutung |
| --- | --- |
| `"oklab"` | Wahrnehmungsbezogene Helligkeit und Farbachsen mischen; Standard. |
| `"oklch"` | Helligkeit, Chroma und Farbton mischen; `hue` wählt den Winkelpfad. |
| `"linear-rgb"` | RGB-Kanäle im linearen Lichtraum mischen. |
| `"srgb"` | Kodierte Display-RGB-Kanäle direkt mischen. |

Für Farben außerhalb von Display-sRGB reduziert `gamut="chroma"` das Chroma
unter Beibehaltung von Helligkeit und Farbton, `"clip"` begrenzt die RGB-Kanäle
und `"error"` schlägt fehl. Dieselbe Option gilt für OKLab-/OKLCH-Konstruktoren
und -Anpassungen.

## Anpassen und messen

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

`Color("blue1").alpha(50%)` setzt die Deckkraft auf die Hälfte. Das Argument
akzeptiert eine Zahl von 0 bis 1 oder einen Prozentwert von 0% bis 100%.
`with_alpha` ist ein Alias.

Wahrnehmungsbezogene Anpassungen verwenden OKLCH. `over` komponiert im linearen
Lichtraum. `luminance` ist die relative Helligkeit im linearen Lichtraum;
`contrast` gibt ein Kontrastverhältnis zurück und erfordert opake Farben.
`distance` ist der euklidische OKLab-Abstand ohne Alpha.

## Umwandlungen

Jede Methode gibt einen Record mit den aufgeführten Feldern zurück:

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

Farboperationen akzeptieren Signale; siehe [Variablen](../variables.md).
Texturpaletten verwenden dieselben Mischregeln; siehe [Texturen](textures.md).
