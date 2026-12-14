# Cores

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

A amostra central percorre o caminho entre as duas cores fixas. O mesmo sinal dá ao fundo sua cor com uma luminosidade menor. Altere o espaço de mistura para `"srgb"` ou `"oklab"` e compare o ponto médio.

## Construtores

Nas assinaturas, `Gamut` abrevia `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` aceita nomes Adwaita/CSS e strings de cor CSS, como `"blue3"`,
`"#3584e4"` ou `"transparent"`. RGB, saturação, luminosidade, valor e alfa
estão em 0..1. `a`/`b` do OKLab têm sinal; croma é não negativo. Ângulos usam
unidades como `210deg`.

## Misturar duas cores

Chame em um valor `Color`:

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount` é a proporção de `other`: 0 retorna `color`, 1 retorna `other`;
0.5 mistura na metade. Deve estar em 0..1.

`space` escolhe como a cor intermediária é calculada

| Valor | Significado |
| --- | --- |
| `"oklab"` | Mistura luminosidade perceptual e eixos de cor; é o padrão. |
| `"oklch"` | Mistura luminosidade, croma e matiz; `hue` seleciona o caminho angular. |
| `"linear-rgb"` | Mistura canais RGB em luz linear. |
| `"srgb"` | Mistura diretamente os canais RGB codificados para exibição. |

Para cores fora do sRGB de exibição, `gamut="chroma"` reduz o croma enquanto
preserva a luminosidade e o matiz, `"clip"` limita os canais RGB e `"error"`
falha. A mesma opção se aplica aos construtores e ajustes OKLab/OKLCH.

## Ajustar e medir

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

`Color("blue1").alpha(50%)` define a opacidade para metade. O argumento aceita
um número de 0 a 1 ou uma porcentagem de 0% a 100%. `with_alpha` é um alias.

Ajustes perceptuais usam OKLCH. `over` faz composição em luz linear. `luminance`
é o brilho relativo em luz linear; `contrast` retorna uma razão de contraste e
requer cores opacas.
`distance` é a distância euclidiana OKLab, excluindo alfa.

## Conversões

Cada método retorna um registro com os campos listados:

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

Operações de cor aceitam sinais; veja [Variáveis](../variables.md). Paletas de
textura usam as mesmas regras de mistura; veja [Texturas](textures.md).
