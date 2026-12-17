# Colori e gradienti

Ebi rappresenta i colori in spazi colore percettivi e di visualizzazione, e riempie gli elementi con valori `Color` uniformi oppure con riempimenti `LinearGradient` a più stop.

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

## Costruttori di colore

Nelle firme seguenti, `Gamut` indica `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` accetta nomi della palette Adwaita (`blue1`–`blue5`, `green1`–`green5`, `yellow1`–`yellow5`, `orange1`–`orange5`, `red1`–`red5`, `purple1`–`purple5`, `brown1`–`brown5`, `light1`–`light5`, `dark1`–`dark5`), nomi di colori CSS, stringhe esadecimali come `"#3584e4"` e `"transparent"`. I canali RGB, la saturazione, la luminosità, il valore e l'alpha sono compresi in `0..1`. In OKLab `a`/`b` hanno segno, la croma è non negativa e gli angoli usano unità come `210deg`.

## Miscelare i colori

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount` è la quota di `other` in `0..1` (`0` restituisce `color`, `1` restituisce `other`).

| `space` | Interpolazione |
| --- | --- |
| `"oklab"` | Luminosità percettiva e assi cromatici opponenti (predefinito). |
| `"oklch"` | Luminosità percettiva, croma e tonalità (`hue` sceglie la direzione dell'arco). |
| `"linear-rgb"` | Canali RGB fisici in luce lineare. |
| `"srgb"` | Canali sRGB codificati per il display. |

Per i risultati fuori gamut, `gamut="chroma"` riduce la croma preservando luminosità e tonalità, `"clip"` limita i canali RGB e `"error"` genera un errore.

## Regolazioni e conversioni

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

- `alpha` (alias `with_alpha`) accetta `0..1` o `0%..100%`.
- `with_lightness`, `with_chroma`, `with_hue` e `rotate_hue` operano in OKLCH.
- `over` esegue la composizione in luce lineare; `luminance` restituisce la luminosità relativa in luce lineare; `contrast` restituisce il rapporto di contrasto tra due colori opachi; `distance` restituisce la distanza euclidea in OKLab (ignorando l'alpha).

Converti un `Color` in record di canali con `color.to_rgb()`, `color.to_hsl()`, `color.to_hsv()`, `color.to_oklab()` o `color.to_oklch()`.

## Gradienti lineari

Gli elementi che accettano un `fill` (`Box`, `Text`, `Path`, `Icon`) accettano anche un `LinearGradient`, tramite utilità di tag oppure con un `fill={LinearGradient(...)}` esplicito.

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

- Passa due estremi (`from` e `to`) oppure una lista ordinata `stops` con `offset` in `0..1` (non entrambi). `0deg` punta a destra e aumenta in senso orario (`90deg` punta verso il basso).
- Sui tag XML, combina un'utilità di direzione (`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` o `bg-gradient-to-*`) con `from-COLOR`, un `via-COLOR` opzionale e un `to-COLOR` opzionale.
- Posiziona gli stop con `from-N%`, `via-N%` e `to-N%` (`from <= via <= to`). Omettendo `to-COLOR` si sfuma gradualmente verso una copia trasparente dello stop precedente. Le utilità di gradiente e un `fill=` esplicito non possono essere combinati sullo stesso tag.
