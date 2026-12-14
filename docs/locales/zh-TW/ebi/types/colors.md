# 顏色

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

中央的色票會在兩種固定顏色之間移動。相同的訊號會以較低的明度提供背景顏色。請將混合空間變更為 `"srgb"` 或 `"oklab"`，並比較其中間點。

## 建構函式

在簽章中，`Gamut` 是 `"chroma" | "clip" | "error"` 的簡寫。

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` 接受 Adwaita/CSS 名稱與 CSS 顏色字串，例如 `"blue3"`、`"#3584e4"` 或 `"transparent"`。RGB、飽和度（saturation）、明度（lightness）、明度值（value）與 Alpha 的範圍皆為 0..1。OKLab 的 `a`/`b` 可帶正負號；彩度（chroma）則為非負數。角度會使用如 `210deg` 的單位。

## 混合兩種顏色

在 `Color` 值上呼叫：

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount` 代表 `other` 所佔的比例：0 傳回 `color`，1 傳回 `other`；0.5 則為等比混合。其值必須介於 0..1 之間。

`space` 決定如何計算中間顏色

| 值 | 意義 |
| --- | --- |
| `"oklab"` | 混合感知明度與色彩軸；此為預設值。 |
| `"oklch"` | 混合明度、彩度與色相；`hue` 會選取角度路徑。 |
| `"linear-rgb"` | 在線性光線下混合 RGB 色版。 |
| `"srgb"` | 直接混合已編碼的顯示器 RGB 色版。 |

對於超出顯示器 sRGB 範圍的顏色，`gamut="chroma"` 會在保留明度與色相的同時降低彩度，`"clip"` 會裁切（clamp）RGB 色版，而 `"error"` 則會失敗報錯。相同的選項亦適用於 OKLab/OKLCH 建構函式與調整方法。

## 調整與量測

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

`Color("blue1").alpha(50%)` 會將不透明度設為一半。引數可接受 0 到 1 之間的數字，或 0% 到 100% 之間的百分比。`with_alpha` 為其別名。

感知調整會使用 OKLCH。`over` 會在線性光線下進行合成。`luminance` 為相對線性光亮度；`contrast` 會傳回對比度，且需要不透明的顏色。`distance` 為歐幾里得 OKLab 距離，不包含 Alpha。

## 轉換

每個方法都會傳回包含所列欄位的記錄：

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

顏色操作接受訊號；請參閱[變數](../variables.md)。紋理調色盤使用相同的混合規則；請參閱[紋理](textures.md)。
