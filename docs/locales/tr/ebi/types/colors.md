# Renkler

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

Ortadaki renk örneği iki sabit renk arasında hareket eder. Aynı sinyal, Arka Plan rengini daha düşük bir açıklık değerinde verir. Karıştırma uzayını `"srgb"` veya `"oklab"` olarak değiştirin ve orta noktayı karşılaştırın.

## Oluşturucular

İmzalarda `Gamut`, `"chroma" | "clip" | "error"` ifadesinin kısaltmasıdır.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color`, `"blue3"`, `"#3584e4"` veya `"transparent"` gibi Adwaita/CSS adlarını ve CSS renk dizelerini kabul eder. RGB, doygunluk, açıklık, değer ve alfa 0..1 aralığındadır. OKLab `a`/`b` işaretlidir; kroma negatif değildir. Açılar `210deg` gibi birimler kullanır.

## İki rengi karıştırma

Bir `Color` değeri üzerinde çağırın:

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount`, `other` renginin payıdır: 0 `color` döndürür, 1 `other` döndürür; 0.5 yarı yarıya harmanlar. 0..1 aralığında olmalıdır.

`space`, ara rengin nasıl hesaplanacağını seçer:

| Değer | Anlamı |
| --- | --- |
| `"oklab"` | Algısal açıklık ve renk eksenlerini harmanlar; varsayılandır. |
| `"oklch"` | Açıklık, kroma ve renk tonunu harmanlar; `hue` açısal yolu seçer. |
| `"linear-rgb"` | Doğrusal ışıkta RGB kanallarını harmanlar. |
| `"srgb"` | Kodlanmış ekran RGB kanallarını doğrudan harmanlar. |

Ekran sRGB aralığı dışındaki renkler için `gamut="chroma"` açıklığı ve renk tonunu koruyarak kromayı azaltır, `"clip"` RGB kanallarını kırpar ve `"error"` hata verir. Aynı seçenek OKLab/OKLCH oluşturucuları ve ayarlamaları için de geçerlidir.

## Ayarlama ve ölçüm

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

`Color("blue1").alpha(50%)` opaklığı yarıya ayarlar. Argüman 0 ile 1 arasında bir sayı veya %0 ile %100 arasında bir yüzde alır. `with_alpha` bir takma addır.

Algısal ayarlamalar OKLCH kullanır. `over` doğrusal ışıkta birleştirir. `luminance` bağıl doğrusal ışık parlaklığıdır; `contrast` bir kontrast oranı döndürür ve opak renkler gerektirir. `distance`, alfa hariç Öklid OKLab mesafesidir.

## Dönüşümler

Her yöntem listelenen alanlara sahip bir kayıt döndürür:

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

Renk işlemleri sinyalleri kabul eder; bkz. [Değişkenler](../variables.md). Doku paletleri aynı karıştırma kurallarını kullanır; bkz. [Dokular](textures.md).
