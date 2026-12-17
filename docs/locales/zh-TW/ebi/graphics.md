# 顏色與漸層

Ebi 在感知色彩空間與顯示色彩空間中表示顏色，並使用純色 `Color` 值或多停駐點 `LinearGradient` 填滿來繪製元素。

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

## 顏色建構函式

在以下簽章中，`Gamut` 代表 `"chroma" | "clip" | "error"`。

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` 接受 Adwaita 調色盤名稱（`blue1`–`blue5`、`green1`–`green5`、`yellow1`–`yellow5`、`orange1`–`orange5`、`red1`–`red5`、`purple1`–`purple5`、`brown1`–`brown5`、`light1`–`light5`、`dark1`–`dark5`）、CSS 顏色名稱、如 `"#3584e4"` 的十六進位字串，以及 `"transparent"`。RGB 色版、飽和度、明度、明度值（value）與 Alpha 的範圍皆為 `0..1`。OKLab 的 `a`/`b` 可帶正負號，彩度（chroma）為非負數，角度則使用如 `210deg` 的單位。

## 混合顏色

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount` 代表 `other` 在 `0..1` 範圍內所佔的比例（`0` 傳回 `color`，`1` 傳回 `other`）。

| `space` | 內插方式 |
| --- | --- |
| `"oklab"` | 感知明度與對立色彩軸（預設）。 |
| `"oklch"` | 感知明度、彩度與色相（`hue` 決定圓弧方向）。 |
| `"linear-rgb"` | 物理線性光 RGB 色版。 |
| `"srgb"` | 顯示器編碼的 sRGB 色版。 |

對於超出色域的結果，`gamut="chroma"` 會在保留明度與色相的同時降低彩度，`"clip"` 會裁切（clamp）RGB 色版，而 `"error"` 則會失敗報錯。

## 調整與轉換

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

- `alpha`（別名 `with_alpha`）接受 `0..1` 或 `0%..100%`。
- `with_lightness`、`with_chroma`、`with_hue` 與 `rotate_hue` 在 OKLCH 中運作。
- `over` 會在線性光下進行合成；`luminance` 傳回相對線性光亮度；`contrast` 傳回兩個不透明顏色之間的對比度；`distance` 傳回歐幾里得 OKLab 距離（忽略 Alpha）。

使用 `color.to_rgb()`、`color.to_hsl()`、`color.to_hsv()`、`color.to_oklab()` 或 `color.to_oklch()` 將 `Color` 轉換為色版記錄。

## 線性漸層

接受 `fill` 的元素（`Box`、`Text`、`Path`、`Icon`）也接受 `LinearGradient`，可透過標籤公用程式或明確的 `fill={LinearGradient(...)}` 指定。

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

- 傳入兩個端點（`from` 與 `to`），或傳入 `offset` 介於 `0..1` 的有序 `stops` 清單（不可同時傳入）。`0deg` 指向右側並依順時針遞增（`90deg` 指向下方）。
- 在 XML 標籤上，將一個方向公用程式（`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` 或 `bg-gradient-to-*`）與 `from-COLOR`、選用的 `via-COLOR` 及選用的 `to-COLOR` 結合使用。
- 使用 `from-N%`、`via-N%` 與 `to-N%` 定位停駐點（`from <= via <= to`）。省略 `to-COLOR` 會平滑淡出為前一個停駐點的透明複本。漸層公用程式與明確的 `fill=` 不可在同一個標籤上同時使用。
