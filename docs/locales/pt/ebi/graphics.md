# Cores e gradientes

O Ebi representa cores em espaços de cor perceptuais e de exibição, e preenche elementos com valores sólidos `Color` ou preenchimentos `LinearGradient` de múltiplas paradas.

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

## Construtores de cor

Nas assinaturas abaixo, `Gamut` representa `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` aceita nomes da paleta Adwaita (`blue1`–`blue5`, `green1`–`green5`, `yellow1`–`yellow5`, `orange1`–`orange5`, `red1`–`red5`, `purple1`–`purple5`, `brown1`–`brown5`, `light1`–`light5`, `dark1`–`dark5`), nomes de cores CSS, strings hexadecimais como `"#3584e4"` e `"transparent"`. Os canais RGB, saturação, luminosidade, valor e alfa ficam em `0..1`. Os valores `a`/`b` do OKLab têm sinal, croma é não negativo e ângulos usam unidades como `210deg`.

## Misturando cores

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount` é a proporção de `other` em `0..1` (`0` retorna `color`, `1` retorna `other`).

| `space` | Interpolação |
| --- | --- |
| `"oklab"` | Luminosidade perceptual e eixos oponentes (padrão). |
| `"oklch"` | Luminosidade perceptual, croma e matiz (`hue` escolhe a direção do arco). |
| `"linear-rgb"` | Canais RGB físicos em luz linear. |
| `"srgb"` | Canais sRGB codificados para exibição. |

Para resultados fora de gama, `gamut="chroma"` reduz o croma preservando a luminosidade e o matiz, `"clip"` limita os canais RGB e `"error"` falha.

## Ajustes e conversões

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

- `alpha` (alias `with_alpha`) aceita `0..1` ou `0%..100%`.
- `with_lightness`, `with_chroma`, `with_hue` e `rotate_hue` operam em OKLCH.
- `over` faz composição em luz linear; `luminance` retorna o brilho relativo em luz linear; `contrast` retorna a razão de contraste entre duas cores opacas; `distance` retorna a distância euclidiana em OKLab (ignorando o alfa).

Converta um `Color` em registros de canais com `color.to_rgb()`, `color.to_hsl()`, `color.to_hsv()`, `color.to_oklab()` ou `color.to_oklch()`.

## Gradientes lineares

Elementos que aceitam `fill` (`Box`, `Text`, `Path`, `Icon`) também aceitam um `LinearGradient`, seja por meio de utilitários de tag ou de um `fill={LinearGradient(...)}` explícito.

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

- Passe dois extremos (`from` e `to`) ou uma lista ordenada `stops` com `offset` em `0..1` (não ambos). `0deg` aponta para a direita e aumenta no sentido horário (`90deg` aponta para baixo).
- Em tags XML, combine um utilitário de direção (`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` ou `bg-gradient-to-*`) com `from-COLOR`, `via-COLOR` opcional e `to-COLOR` opcional.
- Posicione as paradas com `from-N%`, `via-N%` e `to-N%` (`from <= via <= to`). Omitir `to-COLOR` cria um esmaecimento suave até uma cópia transparente da parada anterior. Utilitários de gradiente e um `fill=` explícito não podem ser combinados na mesma tag.
