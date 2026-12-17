# Couleurs et dégradés

Ebi représente les couleurs dans des espaces colorimétriques perceptuels et d’affichage, et peint les éléments soit avec des valeurs `Color` unies, soit avec des remplissages `LinearGradient` à plusieurs étapes.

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

## Constructeurs de couleurs

Dans les signatures ci-dessous, `Gamut` désigne `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` accepte les noms de la palette Adwaita (`blue1`–`blue5`, `green1`–`green5`, `yellow1`–`yellow5`, `orange1`–`orange5`, `red1`–`red5`, `purple1`–`purple5`, `brown1`–`brown5`, `light1`–`light5`, `dark1`–`dark5`), les noms de couleurs CSS, les chaînes hexadécimales telles que `"#3584e4"` et `"transparent"`. Les canaux RVB, la saturation, la luminosité, la valeur et l’alpha sont compris dans `0..1`. Les composantes `a`/`b` d’OKLab sont signées, la chroma est positive ou nulle et les angles utilisent des unités telles que `210deg`.

## Mélange des couleurs

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount` est la proportion de `other` dans `0..1` (`0` renvoie `color`, `1` renvoie `other`).

| `space` | Interpolation |
| --- | --- |
| `"oklab"` | Luminosité perceptuelle et axes chromatiques antagonistes (par défaut). |
| `"oklch"` | Luminosité perceptuelle, chroma et teinte (`hue` choisit le sens de l’arc). |
| `"linear-rgb"` | Canaux RVB physiques en lumière linéaire. |
| `"srgb"` | Canaux sRGB encodés pour l’affichage. |

Pour les résultats hors gamut, `gamut="chroma"` réduit la chroma tout en préservant la luminosité et la teinte, `"clip"` écrête les canaux RVB et `"error"` échoue.

## Ajustements et conversions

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

- `alpha` (alias `with_alpha`) accepte `0..1` ou `0%..100%`.
- `with_lightness`, `with_chroma`, `with_hue` et `rotate_hue` opèrent dans OKLCH.
- `over` effectue une composition en lumière linéaire ; `luminance` renvoie la luminosité relative en lumière linéaire ; `contrast` renvoie le rapport de contraste entre deux couleurs opaques ; `distance` renvoie la distance euclidienne dans OKLab (sans tenir compte de l’alpha).

Convertissez une `Color` en enregistrements de canaux avec `color.to_rgb()`, `color.to_hsl()`, `color.to_hsv()`, `color.to_oklab()` ou `color.to_oklch()`.

## Dégradés linéaires

Les éléments qui acceptent un `fill` (`Box`, `Text`, `Path`, `Icon`) acceptent également un `LinearGradient`, soit via des utilitaires de balise, soit avec un `fill={LinearGradient(...)}` explicite.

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

- Passez soit deux extrémités (`from` et `to`), soit une liste ordonnée `stops` avec `offset` dans `0..1` (pas les deux). `0deg` pointe vers la droite et augmente dans le sens horaire (`90deg` pointe vers le bas).
- Sur les balises XML, combinez un utilitaire de direction (`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` ou `bg-gradient-to-*`) avec `from-COLOR`, un `via-COLOR` facultatif et un `to-COLOR` facultatif.
- Positionnez les arrêts avec `from-N%`, `via-N%` et `to-N%` (`from <= via <= to`). L’omission de `to-COLOR` crée un fondu progressif vers une copie transparente de l’arrêt précédent. Les utilitaires de dégradé et un `fill=` explicite ne peuvent pas être combinés sur la même balise.
