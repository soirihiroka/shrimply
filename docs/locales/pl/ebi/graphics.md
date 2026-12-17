# Kolory i gradienty

Ebi reprezentuje kolory w percepcyjnych i ekranowych przestrzeniach barw oraz maluje elementy jednolitymi wartościami `Color` lub wielostopniowymi wypełnieniami `LinearGradient`.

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

## Konstruktory kolorów

W poniższych sygnaturach `Gamut` oznacza `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` akceptuje nazwy z palety Adwaita (`blue1`–`blue5`, `green1`–`green5`, `yellow1`–`yellow5`, `orange1`–`orange5`, `red1`–`red5`, `purple1`–`purple5`, `brown1`–`brown5`, `light1`–`light5`, `dark1`–`dark5`), nazwy kolorów CSS, zapisy szesnastkowe takie jak `"#3584e4"` oraz `"transparent"`. Kanały RGB, nasycenie, jasność, wartość oraz kanał alfa mieszczą się w zakresie `0..1`. Składowe `a`/`b` w OKLab są ze znakiem, chroma jest nieujemna, a kąty używają jednostek takich jak `210deg`.

## Mieszanie kolorów

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount` określa udział koloru `other` w zakresie `0..1` (`0` zwraca `color`, `1` zwraca `other`).

| `space` | Interpolacja |
| --- | --- |
| `"oklab"` | Percepcyjna jasność i osie barw przeciwstawnych (domyślnie). |
| `"oklch"` | Percepcyjna jasność, chroma i odcień (`hue` wybiera kierunek łuku). |
| `"linear-rgb"` | Fizyczne kanały RGB w przestrzeni światła liniowego. |
| `"srgb"` | Zakodowane kanały sRGB wyświetlacza. |

Dla wyników spoza gamutu `gamut="chroma"` redukuje chromę przy zachowaniu jasności i odcienia, `"clip"` obcina kanały RGB do zakresu, a `"error"` zgłasza błąd.

## Korekty i konwersje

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

- `alpha` (alias `with_alpha`) przyjmuje zakres `0..1` lub `0%..100%`.
- `with_lightness`, `with_chroma`, `with_hue` oraz `rotate_hue` działają w OKLCH.
- `over` nakłada kolory w przestrzeni światła liniowego; `luminance` zwraca względną jasność w świetle liniowym; `contrast` zwraca współczynnik kontrastu między dwoma nieprzezroczystymi kolorami; `distance` zwraca odległość euklidesową w OKLab (z pominięciem kanału alfa).

Przekonwertuj `Color` na rekordy kanałów za pomocą `color.to_rgb()`, `color.to_hsl()`, `color.to_hsv()`, `color.to_oklab()` lub `color.to_oklch()`.

## Gradienty liniowe

Elementy akceptujące `fill` (`Box`, `Text`, `Path`, `Icon`) akceptują również `LinearGradient` — za pomocą klas pomocniczych w znacznikach lub jawnego atrybutu `fill={LinearGradient(...)}`.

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

- Przekaż dwa punkty końcowe (`from` i `to`) albo uporządkowaną listę `stops` z wartościami `offset` w zakresie `0..1` (nie oba naraz). Kąt `0deg` wskazuje w prawo i rośnie zgodnie z ruchem wskazówek zegara (`90deg` wskazuje w dół).
- Na znacznikach XML połącz jedną klasę kierunku (`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` lub `bg-gradient-to-*`) z `from-COLOR`, opcjonalnym `via-COLOR` i opcjonalnym `to-COLOR`.
- Rozmieszczaj punkty zatrzymania za pomocą `from-N%`, `via-N%` i `to-N%` (`from <= via <= to`). Pominięcie `to-COLOR` powoduje płynne zanikanie do przezroczystej kopii poprzedniego punktu. Klas pomocniczych gradientu i jawnego `fill=` nie można łączyć na tym samym znaczniku.
