# الألوان والتدرجات

يمثّل Ebi الألوان في فضاءات ألوان إدراكية وفضاءات عرض، ويلوّن العناصر إما بقيم `Color` خالصة أو بتعبئات `LinearGradient` متعددة نقاط التوقف.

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

## مُنشئات الألوان

في التواقيع أدناه، يختصر `Gamut` القيم `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

يقبل `Color` أسماء لوحة Adwaita (`blue1`–`blue5`، و`green1`–`green5`، و`yellow1`–`yellow5`، و`orange1`–`orange5`، و`red1`–`red5`، و`purple1`–`purple5`، و`brown1`–`brown5`، و`light1`–`light5`، و`dark1`–`dark5`)، وأسماء ألوان CSS، وسلاسل الألوان الست عشرية مثل `"#3584e4"`، و`"transparent"`. تقع قنوات RGB، والتشبع (saturation)، والإضاءة (lightness)، والقيمة (value)، والشفافية (alpha) في النطاق `0..1`. قيمتا `a`/`b` في OKLab لهما إشارة، والكروما (chroma) غير سالبة، وتستخدم الزوايا وحدات مثل `210deg`.

## مزج الألوان

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount` هو نصيب `other` في النطاق `0..1` (`0` يُرجع `color`، و`1` يُرجع `other`).

| `space` | الاستيفاء |
| --- | --- |
| `"oklab"` | الإضاءة الإدراكية ومحاور الألوان المتقابلة (الافتراضي). |
| `"oklch"` | الإضاءة الإدراكية والكروما ودرجة اللون (يحدد `hue` اتجاه القوس). |
| `"linear-rgb"` | قنوات RGB الفيزيائية في الضوء الخطي. |
| `"srgb"` | قنوات sRGB المشفرة للعرض. |

بالنسبة للنتائج الواقعة خارج نطاق الألوان (out-of-gamut)، يقلل `gamut="chroma"` الكروما مع الحفاظ على الإضاءة ودرجة اللون، ويقوم `"clip"` بتقييد قنوات RGB، بينما يفشل `"error"`.

## التعديلات والتحويلات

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

- يقبل `alpha` (والاسم البديل `with_alpha`) القيم `0..1` أو `0%..100%`.
- تعمل الدوال `with_lightness` و`with_chroma` و`with_hue` و`rotate_hue` في فضاء OKLCH.
- يركّب `over` في الضوء الخطي؛ وتُرجع `luminance` السطوع النسبي في الضوء الخطي؛ وتُرجع `contrast` نسبة التباين بين لونين معتمين؛ وتُرجع `distance` المسافة الإقليدية في OKLab (مع تجاهل قناة الشفافية alpha).

حوّل قيمة `Color` إلى سجلات قنوات باستخدام `color.to_rgb()` أو `color.to_hsl()` أو `color.to_hsv()` أو `color.to_oklab()` أو `color.to_oklch()`.

## التدرجات الخطية

تقبل العناصر التي تدعم `fill` (`Box` و`Text` و`Path` و`Icon`) أيضًا قيمة `LinearGradient`، إما عبر أدوات الوسوم المساعدة أو عبر `fill={LinearGradient(...)}` صريح.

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

- مرّر إما نقطتي طرف (`from` و`to`) أو قائمة `stops` مرتّبة تكون فيها قيمة `offset` ضمن `0..1` (وليس كليهما). يشير `0deg` إلى اليمين ويزداد باتجاه عقارب الساعة (`90deg` يشير إلى الأسفل).
- في وسوم XML، اجمع أداة اتجاه واحدة (`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` أو `bg-gradient-to-*`) مع `from-COLOR`، و`via-COLOR` اختياريًا، و`to-COLOR` اختياريًا.
- حدّد مواضع نقاط التوقف باستخدام `from-N%` و`via-N%` و`to-N%` (`from <= via <= to`). يؤدي حذف `to-COLOR` إلى تلاشي التدرج بسلاسة نحو نسخة شفافة من نقطة التوقف السابقة. لا يمكن الجمع بين أدوات التدرج المساعدة و`fill=` صريح على الوسم نفسه.
