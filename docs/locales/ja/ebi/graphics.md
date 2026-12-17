# 色とグラデーション

Ebi は知覚色空間およびディスプレイ色空間で色を表現し、単色の `Color` 値または複数ストップの `LinearGradient` 塗りつぶしで要素を描画します。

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

## 色のコンストラクタ

以下のシグネチャでは、`Gamut` は `"chroma" | "clip" | "error"` を表します。

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` は Adwaita パレット名（`blue1`–`blue5`、`green1`–`green5`、`yellow1`–`yellow5`、`orange1`–`orange5`、`red1`–`red5`、`purple1`–`purple5`、`brown1`–`brown5`、`light1`–`light5`、`dark1`–`dark5`）、CSS カラー名、`"#3584e4"` などの 16 進文字列、および `"transparent"` を受け取ります。RGB チャンネル、彩度、明度、明度（value）、アルファは `0..1` の範囲です。OKLab の `a`/`b` は符号付き、彩度（chroma）は非負であり、角度には `210deg` などの単位を使用します。

## 色の混色

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount` は `0..1` の範囲における `other` の割合です（`0` は `color` を返し、`1` は `other` を返します）。

| `space` | 補間 |
| --- | --- |
| `"oklab"` | 知覚的な明度と反対色軸（デフォルト）。 |
| `"oklch"` | 知覚的な明度、彩度、色相（`hue` で円弧の方向を選択）。 |
| `"linear-rgb"` | 物理的なリニアライト RGB チャンネル。 |
| `"srgb"` | ディスプレイエンコードされた sRGB チャンネル。 |

色域外の結果に対して、`gamut="chroma"` は明度と色相を保ったまま彩度を下げ、`"clip"` は RGB チャンネルをクランプし、`"error"` は失敗します。

## 調整と変換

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

- `alpha`（エイリアス `with_alpha`）は `0..1` または `0%..100%` を受け取ります。
- `with_lightness`、`with_chroma`、`with_hue`、`rotate_hue` は OKLCH で動作します。
- `over` はリニアライト空間で合成します。`luminance` は相対的なリニアライト輝度を返します。`contrast` は 2 つの不透明な色のコントラスト比を返します。`distance` はユークリッド OKLab 距離を返します（アルファは無視されます）。

`color.to_rgb()`、`color.to_hsl()`、`color.to_hsv()`、`color.to_oklab()`、または `color.to_oklch()` を使用して、`Color` をチャンネルレコードに変換できます。

## 線形グラデーション

`fill` を受け取る要素（`Box`、`Text`、`Path`、`Icon`）は、タグユーティリティまたは明示的な `fill={LinearGradient(...)}` のいずれかを通じて `LinearGradient` も受け取れます。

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

- 2 つの端点（`from` と `to`）か、`offset` が `0..1` の範囲にある順序付き `stops` リストのいずれか一方を渡します（両方は指定できません）。`0deg` は右を指し、時計回りに増加します（`90deg` は下を指します）。
- XML タグでは、1 つの方向ユーティリティ（`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` または `bg-gradient-to-*`）と `from-COLOR`、任意の `via-COLOR`、任意の `to-COLOR` を組み合わせます。
- `from-N%`、`via-N%`、`to-N%` でストップ位置を指定します（`from <= via <= to`）。`to-COLOR` を省略すると、直前のストップの透明なコピーへ滑らかにフェードします。グラデーションユーティリティと明示的な `fill=` は同じタグで併用できません。
