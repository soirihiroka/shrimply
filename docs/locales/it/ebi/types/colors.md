# Colori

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

Il campione centrale si sposta tra i due colori fissi. Lo stesso segnale assegna allo sfondo il suo colore a una luminosità inferiore. Cambia lo spazio di miscelazione in `"srgb"` o `"oklab"` e confronta il punto intermedio.

## Costruttori

Nelle firme, `Gamut` abbrevia `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` accetta nomi Adwaita/CSS e stringhe di colore CSS, come `"blue3"`,
`"#3584e4"` o `"transparent"`. RGB, saturazione, luminosità, valore e alpha
sono nell'intervallo 0..1. In OKLab `a`/`b` hanno segno; la croma è non negativa. Gli angoli utilizzano
unità come `210deg`.

## Miscelare due colori

Chiama su un valore `Color`:

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount` è la quota di `other`: 0 restituisce `color`, 1 restituisce `other`;
0.5 miscela a metà. Deve essere compreso in 0..1.

`space` sceglie come viene calcolato il colore intermedio

| Valore | Significato |
| --- | --- |
| `"oklab"` | Miscela luminosità percettiva e assi cromatici; è il valore predefinito. |
| `"oklch"` | Miscela luminosità, croma e tonalità; `hue` seleziona il percorso angolare. |
| `"linear-rgb"` | Miscela i canali RGB in luce lineare. |
| `"srgb"` | Miscela direttamente i canali RGB codificati per il display. |

Per i colori al di fuori dello spazio sRGB del display, `gamut="chroma"` riduce la croma
preservando luminosità e tonalità, `"clip"` limita i canali RGB e `"error"`
genera un errore. La stessa opzione si applica ai costruttori e alle regolazioni OKLab/OKLCH.

## Regolare e misurare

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

`Color("blue1").alpha(50%)` imposta l'opacità alla metà. L'argomento accetta
un numero da 0 a 1 oppure una percentuale da 0% a 100%. `with_alpha` è un alias.

Le regolazioni percettive utilizzano OKLCH. `over` esegue la composizione in luce lineare. `luminance` è
la luminanza relativa in luce lineare; `contrast` restituisce un rapporto di contrasto e
richiede colori opachi.
`distance` è la distanza euclidea in OKLab, escluso l'alpha.

## Conversioni

Ogni metodo restituisce un record con i campi elencati:

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

Le operazioni sui colori accettano segnali; vedi [Variabili](../variables.md). Le palette delle texture usano le
stesse regole di miscelazione; vedi [Texture](textures.md).
