# 颜色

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

中心的色块在两种固定颜色之间过渡。同一信号还为背景提供较低亮度的颜色。将混合空间更改为 `"srgb"` 或 `"oklab"`，并比较中点处的颜色效果。

## 构造函数

在签名中，`Gamut` 是 `"chroma" | "clip" | "error"` 的缩写。

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` 接受 Adwaita/CSS 名称以及 CSS 颜色字符串，例如 `"blue3"`、`"#3584e4"` 或 `"transparent"`。RGB、饱和度、亮度、明度和透明度（alpha）均在 0..1 范围内。OKLab 的 `a`/`b` 带有符号；色度（chroma）为非负值。角度使用诸如 `210deg` 的单位。

## 混合两种颜色

在 `Color` 值上调用：

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount` 是 `other` 所占的比例：0 返回 `color`，1 返回 `other`；0.5 表示等比混合。该值必须在 0..1 范围内。

`space` 选择中间颜色的计算方式

| 值 | 含义 |
| --- | --- |
| `"oklab"` | 混合感知亮度与色彩轴；为默认值。 |
| `"oklch"` | 混合亮度、色度与色相；`hue` 选择角度路径。 |
| `"linear-rgb"` | 在线性光空间中混合 RGB 通道。 |
| `"srgb"` | 直接混合编码后的显示 RGB 通道。 |

对于超出显示 sRGB 色域的颜色，`gamut="chroma"` 会在保留亮度和色相的同时降低色度，`"clip"` 会截断 RGB 通道，而 `"error"` 会报错。相同的选项也适用于 OKLab/OKLCH 构造函数与调整操作。

## 调整与测量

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

`Color("blue1").alpha(50%)` 将不透明度设为一半。参数接受 0 到 1 之间的数值或 0% 到 100% 之间的百分比。`with_alpha` 是其别名。

感知调整使用 OKLCH。`over` 在线性光空间中进行合成。`luminance` 是相对线性光亮度；`contrast` 返回对比度，且要求颜色不透明。`distance` 是不包含 alpha 通道的欧几里得 OKLab 距离。

## 转换

每个方法都会返回包含所列字段的记录：

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

颜色操作接受信号；请参阅[变量](../variables.md)。纹理调色板使用相同的混合规则；请参阅[纹理](textures.md)。
