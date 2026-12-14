# Kolory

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

Środkowa próbka przechodzi między dwoma stałymi kolorami. Ten sam sygnał nadaje kolor tłu przy niższej jasności. Zmień przestrzeń mieszania na `"srgb"` lub `"oklab"` i porównaj punkt środkowy.

## Konstruktory

W sygnaturach `Gamut` stanowi skrót dla `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` akceptuje nazwy Adwaita/CSS oraz napisy kolorów CSS, takie jak `"blue3"`,
`"#3584e4"` lub `"transparent"`. Składowe RGB, nasycenie, jasność, wartość
oraz kanał alfa mieszczą się w zakresie 0..1. Składowe `a`/`b` w OKLab są ze
znakiem; chroma jest nieujemna. Kąty używają jednostek takich jak `210deg`.

## Mieszanie dwóch kolorów

Wywołuj na wartości typu `Color`:

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount` określa udział koloru `other`: 0 zwraca `color`, 1 zwraca `other`,
a 0.5 miesza je po równo. Wartość musi mieścić się w zakresie 0..1.

`space` wybiera sposób obliczania koloru pośredniego

| Wartość | Znaczenie |
| --- | --- |
| `"oklab"` | Miesza percepcyjną jasność oraz osie barwne; opcja domyślna. |
| `"oklch"` | Miesza jasność, chromę i odcień; `hue` wybiera kątową ścieżkę przejścia. |
| `"linear-rgb"` | Miesza kanały RGB w przestrzeni światła liniowego. |
| `"srgb"` | Miesza bezpośrednio zakodowane kanały RGB wyświetlacza. |

Dla kolorów spoza przestrzeni sRGB wyświetlacza `gamut="chroma"` redukuje chromę
przy zachowaniu jasności i odcienia, `"clip"` obcina kanały RGB do zakresu, a
`"error"` zgłasza błąd. Ta sama opcja ma zastosowanie do konstruktorów i korekt
OKLab/OKLCH.

## Korygowanie i pomiary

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

`Color("blue1").alpha(50%)` ustawia krycie na połowę. Argument przyjmuje
liczbę od 0 do 1 lub wartość procentową od 0% do 100%. `with_alpha` jest aliasem.

Korekty percepcyjne wykorzystują OKLCH. `over` nakłada kolory w przestrzeni światła
liniowego. `luminance` oznacza względną luminancję w świetle liniowym; `contrast`
zwraca współczynnik kontrastu i wymaga kolorów nieprzezroczystych.
`distance` to odległość euklidesowa w przestrzeni OKLab, z wyłączeniem kanału alfa.

## Konwersje

Każda metoda zwraca rekord z wymienionymi polami:

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

Operacje na kolorach akceptują sygnały; zobacz [Zmienne](../variables.md). Palety
tekstur stosują te same reguły mieszania; zobacz [Tekstury](textures.md).
