# 颜色与渐变

Ebi 在感知色彩空间和显示色彩空间中表示颜色，并使用纯色 `Color` 值或多色标 `LinearGradient` 填充来绘制元素。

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

## 颜色构造函数

在以下签名中，`Gamut` 表示 `"chroma" | "clip" | "error"`。

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` 接受 Adwaita 调色板名称（`blue1`–`blue5`、`green1`–`green5`、`yellow1`–`yellow5`、`orange1`–`orange5`、`red1`–`red5`、`purple1`–`purple5`、`brown1`–`brown5`、`light1`–`light5`、`dark1`–`dark5`）、CSS 颜色名称、十六进制字符串（如 `"#3584e4"`）以及 `"transparent"`。RGB 通道、饱和度、亮度、明度和透明度（alpha）均在 `0..1` 范围内。OKLab 的 `a`/`b` 带有符号，色度（chroma）为非负值，角度使用诸如 `210deg` 的单位。

## 混合颜色

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount` 是 `other` 在 `0..1` 范围内所占的比例（`0` 返回 `color`，`1` 返回 `other`）。

| `space` | 插值方式 |
| --- | --- |
| `"oklab"` | 感知亮度与对立色轴（默认）。 |
| `"oklch"` | 感知亮度、色度与色相（`hue` 选择圆弧方向）。 |
| `"linear-rgb"` | 物理线性光 RGB 通道。 |
| `"srgb"` | 显示编码的 sRGB 通道。 |

对于超出色域的结果，`gamut="chroma"` 会在保留亮度和色相的同时降低色度，`"clip"` 会截断 RGB 通道，而 `"error"` 会报错。

## 调整与转换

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

- `alpha`（别名 `with_alpha`）接受 `0..1` 或 `0%..100%`。
- `with_lightness`、`with_chroma`、`with_hue` 和 `rotate_hue` 在 OKLCH 空间中运行。
- `over` 在线性光空间中进行合成；`luminance` 返回相对线性光亮度；`contrast` 返回两个不透明颜色之间的对比度；`distance` 返回欧几里得 OKLab 距离（忽略 alpha 通道）。

使用 `color.to_rgb()`、`color.to_hsl()`、`color.to_hsv()`、`color.to_oklab()` 或 `color.to_oklch()` 将 `Color` 转换为通道记录。

## 线性渐变

接受 `fill` 的元素（`Box`、`Text`、`Path`、`Icon`）也接受 `LinearGradient`，既可以通过标签实用类指定，也可以显式传入 `fill={LinearGradient(...)}`。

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

- 传入两个端点（`from` 和 `to`）或一个 `offset` 在 `0..1` 范围内的有序 `stops` 列表（不可同时传入）。`0deg` 指向右侧并按顺时针递增（`90deg` 指向下方）。
- 在 XML 标签上，将一个方向实用类（`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` 或 `bg-gradient-to-*`）与 `from-COLOR`、可选的 `via-COLOR` 及可选的 `to-COLOR` 组合使用。
- 使用 `from-N%`、`via-N%` 和 `to-N%` 定位色标（`from <= via <= to`）。省略 `to-COLOR` 会平滑淡出为上一个色标的透明副本。渐变实用类与显式 `fill=` 不能在同一标签上同时使用。
