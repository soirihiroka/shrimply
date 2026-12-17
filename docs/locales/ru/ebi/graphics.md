# Цвета и градиенты

Ebi представляет цвета в перцептивных и экранных цветовых пространствах и заливает элементы либо сплошными значениями `Color`, либо многоступенчатыми градиентами `LinearGradient`.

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

## Конструкторы цветов

В приведённых ниже сигнатурах `Gamut` обозначает `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` принимает имена из палитры Adwaita (`blue1`–`blue5`, `green1`–`green5`, `yellow1`–`yellow5`, `orange1`–`orange5`, `red1`–`red5`, `purple1`–`purple5`, `brown1`–`brown5`, `light1`–`light5`, `dark1`–`dark5`), имена цветов CSS, шестнадцатеричные строки вроде `"#3584e4"` и `"transparent"`. Каналы RGB, насыщенность, светлота, яркость (value) и альфа-канал лежат в диапазоне `0..1`. Компоненты `a`/`b` в OKLab знаковые, цветность (chroma) неотрицательна, а углы задаются с единицами измерения вроде `210deg`.

## Смешивание цветов

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount` задаёт долю `other` в диапазоне `0..1` (`0` возвращает `color`, `1` возвращает `other`).

| `space` | Интерполяция |
| --- | --- |
| `"oklab"` | Перцептивная светлота и оппонентные оси (по умолчанию). |
| `"oklch"` | Перцептивная светлота, цветность и оттенок (`hue` выбирает направление по дуге). |
| `"linear-rgb"` | Физические каналы RGB в линейном свете. |
| `"srgb"` | Закодированные экранные каналы sRGB. |

Для результатов за пределами цветового охвата `gamut="chroma"` уменьшает цветность с сохранением светлоты и оттенка, `"clip"` ограничивает каналы RGB, а `"error"` завершается ошибкой.

## Корректировки и преобразования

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

- `alpha` (псевдоним `with_alpha`) принимает `0..1` или `0%..100%`.
- `with_lightness`, `with_chroma`, `with_hue` и `rotate_hue` работают в OKLCH.
- `over` выполняет композицию в линейном свете; `luminance` возвращает относительную яркость в линейном свете; `contrast` возвращает коэффициент контрастности между двумя непрозрачными цветами; `distance` возвращает евклидово расстояние в OKLab (без учёта альфа-канала).

Преобразуйте `Color` в записи каналов с помощью `color.to_rgb()`, `color.to_hsl()`, `color.to_hsv()`, `color.to_oklab()` или `color.to_oklch()`.

## Линейные градиенты

Элементы, принимающие `fill` (`Box`, `Text`, `Path`, `Icon`), также принимают `LinearGradient` — через утилиты тегов или явный атрибут `fill={LinearGradient(...)}`.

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

- Передайте либо две крайние точки (`from` и `to`), либо упорядоченный список `stops` со значениями `offset` в диапазоне `0..1` (но не оба варианта сразу). `0deg` направлен вправо и увеличивается по часовой стрелке (`90deg` направлен вниз).
- На XML-тегах сочетайте одну утилиту направления (`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` или `bg-gradient-to-*`) с `from-COLOR`, необязательным `via-COLOR` и необязательным `to-COLOR`.
- Задавайте позиции остановок с помощью `from-N%`, `via-N%` и `to-N%` (`from <= via <= to`). Если опустить `to-COLOR`, градиент плавно растворится в прозрачную копию предыдущей остановки. Утилиты градиента и явный `fill=` нельзя комбинировать на одном теге.
