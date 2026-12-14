# Colores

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

La muestra central se desplaza entre los dos colores fijos. La misma señal le da su color al fondo con una luminosidad menor. Cambia el espacio de mezcla a `"srgb"` o `"oklab"` y compara el punto medio.

## Constructores

En las signaturas, `Gamut` abrevia `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` acepta nombres de Adwaita/CSS y cadenas de color CSS, como `"blue3"`,
`"#3584e4"` o `"transparent"`. RGB, saturación, luminosidad, valor y alfa
están en 0..1. Los valores `a`/`b` de OKLab llevan signo; el croma no es negativo. Los ángulos usan
unidades como `210deg`.

## Mezclar dos colores

Llama sobre un valor `Color`:

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount` es la proporción de `other`: 0 devuelve `color`, 1 devuelve `other`;
0.5 mezcla a la mitad. Debe estar en 0..1.

`space` elige cómo se calcula el color intermedio

| Valor | Significado |
| --- | --- |
| `"oklab"` | Mezcla la luminosidad perceptual y los ejes de color; es el valor predeterminado. |
| `"oklch"` | Mezcla luminosidad, croma y tono; `hue` selecciona la trayectoria angular. |
| `"linear-rgb"` | Mezcla los canales RGB en luz lineal. |
| `"srgb"` | Mezcla directamente los canales RGB codificados para pantalla. |

Para colores fuera del espacio sRGB de pantalla, `gamut="chroma"` reduce el croma
preservando la luminosidad y el tono, `"clip"` recorta los canales RGB y `"error"`
falla. La misma opción se aplica a los constructores y ajustes OKLab/OKLCH.

## Ajustar y medir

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

`Color("blue1").alpha(50%)` establece la opacidad a la mitad. El argumento acepta
un número de 0 a 1 o un porcentaje de 0% a 100%. `with_alpha` es un alias.

Los ajustes perceptuales usan OKLCH. `over` compone en luz lineal. `luminance` es
el brillo relativo en luz lineal; `contrast` devuelve una relación de contraste y
requiere colores opacos.
`distance` es la distancia euclidiana en OKLab, excluyendo el alfa.

## Conversiones

Cada método devuelve un registro con los campos listados:

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

Las operaciones de color aceptan señales; consulta [Variables](../variables.md). Las paletas de texturas usan las
mismas reglas de mezcla; consulta [Texturas](textures.md).
