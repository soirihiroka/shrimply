# 色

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

中央の見本は 2 つの固定された色の間を移動します。同じシグナルが、より低い明度で背景に色を与えます。混色空間を `"srgb"` または `"oklab"` に変更して中間点を比較してみてください。

## コンストラクタ

シグネチャにおいて、`Gamut` は `"chroma" | "clip" | "error"` の略記です。

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` は、`"blue3"`、`"#3584e4"`、`"transparent"` などの Adwaita/CSS 名や CSS カラー文字列を受け取ります。RGB、彩度、明度、明度（value）、およびアルファは 0..1 の範囲です。OKLab の `a`/`b` は符号付きで、彩度（chroma）は非負です。角度には `210deg` などの単位を使用します。

## 2つの色を混色する

`Color` 値に対して呼び出します。

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount` は `other` の割合です。0 は `color` を返し、1 は `other` を返し、0.5 は半分ずつブレンドします。0..1 の範囲である必要があります。

`space` は中間色の計算方法を選択します。

| 値 | 意味 |
| --- | --- |
| `"oklab"` | 知覚的な明度と色軸をブレンドします（デフォルト）。 |
| `"oklch"` | 明度、彩度、色相をブレンドします。`hue` で角度の経路を選択します。 |
| `"linear-rgb"` | リニアライト空間で RGB チャンネルをブレンドします。 |
| `"srgb"` | エンコードされたディスプレイ RGB チャンネルを直接ブレンドします。 |

ディスプレイの sRGB 域外の色に対しては、`gamut="chroma"` は明度と色相を保ったまま彩度を下げ、`"clip"` は RGB チャンネルをクランプし、`"error"` は失敗します。同じオプションは OKLab/OKLCH のコンストラクタや調整にも適用されます。

## 調整と計測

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

`Color("blue1").alpha(50%)` は不透明度を半分に設定します。引数には 0 から 1 の数値、または 0% から 100% のパーセンテージを取ります。`with_alpha` はエイリアスです。

知覚的な調整には OKLCH を使用します。`over` はリニアライト空間で合成します。`luminance` は相対的なリニアライト輝度です。`contrast` はコントラスト比を返し、不透明な色が必要です。`distance` はアルファを除いたユークリッド OKLab 距離です。

## 変換

各メソッドは、記載されたフィールドを持つレコードを返します。

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

色の操作はシグナルを受け取ります。[変数](../variables.md)を参照してください。テクスチャパレットも同じ混色ルールを使用します。[テクスチャ](textures.md)を参照してください。
