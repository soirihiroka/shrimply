# Цвета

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

Центральный образец перемещается между двумя фиксированными цветами. Тот же сигнал задаёт цвет фона с меньшей светлотой. Измените пространство смешивания на `"srgb"` или `"oklab"` и сравните промежуточный цвет.

## Конструкторы

В сигнатурах `Gamut` является сокращением для `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` принимает имена Adwaita/CSS и строковые представления цветов CSS, такие как `"blue3"`, `"#3584e4"` или `"transparent"`. Значения RGB, насыщенности, светлоты, яркости (value) и альфа-канала задаются в диапазоне 0..1. Компоненты `a`/`b` в OKLab знаковые; цветность (chroma) неотрицательна. Для углов используются единицы измерения вроде `210deg`.

## Смешивание двух цветов

Вызывается на значении `Color`:

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount` задаёт долю `other`: 0 возвращает `color`, 1 возвращает `other`; 0.5 смешивает пополам. Значение должно находиться в диапазоне 0..1.

`space` выбирает способ вычисления промежуточного цвета

| Значение | Описание |
| --- | --- |
| `"oklab"` | Смешивание перцептивной светлоты и цветовых осей; используется по умолчанию. |
| `"oklch"` | Смешивание светлоты, цветности и оттенка; `hue` выбирает направление по цветовому кругу. |
| `"linear-rgb"` | Смешивание каналов RGB в линейном свете. |
| `"srgb"` | Прямое смешивание закодированных каналов RGB дисплея. |

Для цветов за пределами экранного пространства sRGB `gamut="chroma"` уменьшает цветность с сохранением светлоты и оттенка, `"clip"` ограничивает каналы RGB, а `"error"` завершается ошибкой. Этот же параметр применяется к конструкторам и корректировкам OKLab/OKLCH.

## Корректировка и измерение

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

`Color("blue1").alpha(50%)` устанавливает непрозрачность на половину. В качестве аргумента принимается число от 0 до 1 или процент от 0% до 100%. `with_alpha` является псевдонимом.

Перцептивные корректировки используют OKLCH. `over` выполняет наложение в линейном свете. `luminance` — относительная яркость в линейном свете; `contrast` возвращает коэффициент контрастности и требует непрозрачных цветов. `distance` — евклидово расстояние в OKLab без учёта альфа-канала.

## Преобразования

Каждый метод возвращает запись с перечисленными полями:

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

Операции с цветами принимают сигналы; см. [Переменные](../variables.md). Палитры текстур используют те же правила смешивания; см. [Текстуры](textures.md).
