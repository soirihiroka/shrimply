# Couleurs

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

L’échantillon central se déplace entre les deux couleurs fixes. Le même signal donne à l’arrière-plan sa couleur à une luminosité plus faible. Changez l’espace de mélange en `"srgb"` ou `"oklab"` et comparez le point médian.

## Constructeurs

Dans les signatures, `Gamut` abrège `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` accepte les noms Adwaita/CSS et les chaînes de couleur CSS, telles que
`"blue3"`, `"#3584e4"` ou `"transparent"`. Le RVB, la saturation, la luminosité,
la valeur et l’alpha sont compris dans `0..1`. Les composantes `a`/`b` d’OKLab
sont signées ; la chroma est positive ou nulle. Les angles utilisent des unités
telles que `210deg`.

## Mélanger deux couleurs

À appeler sur une valeur `Color` :

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount` est la proportion de `other` : 0 renvoie `color`, 1 renvoie `other` ;
0,5 effectue un mélange à mi-chemin. Cette valeur doit être comprise entre 0 et 1.

`space` détermine comment la couleur intermédiaire est calculée :

| Valeur | Signification |
| --- | --- |
| `"oklab"` | Mélange perceptuel de la luminosité et des axes de couleur ; valeur par défaut. |
| `"oklch"` | Mélange de la luminosité, de la chroma et de la teinte ; `hue` sélectionne le trajet angulaire. |
| `"linear-rgb"` | Mélange les canaux RVB en lumière linéaire. |
| `"srgb"` | Mélange directement les canaux RVB encodés pour l’affichage. |

Pour les couleurs hors du gamut sRGB d’affichage, `gamut="chroma"` réduit la
chroma tout en préservant la luminosité et la teinte, `"clip"` écrête les canaux
RVB et `"error"` échoue. La même option s’applique aux constructeurs et aux
ajustements OKLab/OKLCH.

## Ajuster et mesurer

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

`Color("blue1").alpha(50%)` fixe l’opacité à la moitié. L’argument accepte un
nombre de 0 à 1 ou un pourcentage de 0 % à 100 %. `with_alpha` est un alias.

Les ajustements perceptuels utilisent OKLCH. `over` effectue une composition en
lumière linéaire. `luminance` est la luminosité relative en lumière linéaire ;
`contrast` renvoie un rapport de contraste et exige des couleurs opaques.
`distance` est la distance euclidienne dans OKLab, hors alpha.

## Conversions

Chaque méthode renvoie un enregistrement avec les champs listés :

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

Les opérations sur les couleurs acceptent les signaux ; voir
[Variables](../variables.md). Les palettes de textures utilisent les mêmes
règles de mélange ; voir [Textures](textures.md).
