# Renkler ve Gradyanlar

Ebi, renkleri algısal ve ekran renk uzaylarında temsil eder ve öğeleri düz `Color` değerleriyle ya da çok duraklı `LinearGradient` dolgularıyla boyar.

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

## Renk oluşturucuları

Aşağıdaki imzalarda `Gamut`, `"chroma" | "clip" | "error"` ifadesini temsil eder.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color`; Adwaita palet adlarını (`blue1`–`blue5`, `green1`–`green5`, `yellow1`–`yellow5`, `orange1`–`orange5`, `red1`–`red5`, `purple1`–`purple5`, `brown1`–`brown5`, `light1`–`light5`, `dark1`–`dark5`), CSS renk adlarını, `"#3584e4"` gibi onaltılık dizeleri ve `"transparent"` değerini kabul eder. RGB kanalları, doygunluk, açıklık, değer ve alfa `0..1` aralığındadır. OKLab `a`/`b` işaretlidir, kroma negatif değildir ve açılar `210deg` gibi birimler kullanır.

## Renkleri karıştırma

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount`, `0..1` aralığında `other` renginin payıdır (`0` `color` döndürür, `1` `other` döndürür).

| `space` | Enterpolasyon |
| --- | --- |
| `"oklab"` | Algısal açıklık ve karşıt renk eksenleri (varsayılan). |
| `"oklch"` | Algısal açıklık, kroma ve renk tonu (`hue` yay yönünü seçer). |
| `"linear-rgb"` | Fiziksel doğrusal ışık RGB kanalları. |
| `"srgb"` | Ekran kodlamalı sRGB kanalları. |

Gamut dışı sonuçlar için `gamut="chroma"` açıklığı ve renk tonunu koruyarak kromayı azaltır, `"clip"` RGB kanallarını kırpar ve `"error"` hata verir.

## Ayarlamalar ve dönüşümler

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

- `alpha` (takma adı `with_alpha`) `0..1` veya `0%..100%` kabul eder.
- `with_lightness`, `with_chroma`, `with_hue` ve `rotate_hue` OKLCH uzayında çalışır.
- `over` doğrusal ışıkta birleştirir; `luminance` bağıl doğrusal ışık parlaklığını döndürür; `contrast` iki opak renk arasındaki kontrast oranını döndürür; `distance` Öklid OKLab mesafesini döndürür (alfayı yok sayar).

Bir `Color` değerini `color.to_rgb()`, `color.to_hsl()`, `color.to_hsv()`, `color.to_oklab()` veya `color.to_oklch()` ile kanal kayıtlarına dönüştürün.

## Doğrusal gradyanlar

`fill` kabul eden öğeler (`Box`, `Text`, `Path`, `Icon`), etiket yardımcıları veya açık bir `fill={LinearGradient(...)}` aracılığıyla `LinearGradient` da kabul eder.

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

- İki uç nokta (`from` ve `to`) ya da `offset` değerleri `0..1` aralığında olan sıralı bir `stops` listesi geçin (ikisini birden değil). `0deg` sağa bakar ve saat yönünde artar (`90deg` aşağıya bakar).
- XML etiketlerinde tek bir yön yardımcısını (`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` veya `bg-gradient-to-*`) `from-COLOR`, isteğe bağlı `via-COLOR` ve isteğe bağlı `to-COLOR` ile birleştirin.
- Durakları `from-N%`, `via-N%` ve `to-N%` ile konumlandırın (`from <= via <= to`). `to-COLOR` belirtilmezse önceki durağın saydam bir kopyasına doğru yumuşakça solar. Gradyan yardımcıları ile açık bir `fill=` aynı etikette birlikte kullanılamaz.
