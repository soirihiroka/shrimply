# الألوان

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

تتحرك العينة الوسطى بين اللونين الثابتين. وتمنح الإشارة نفسها الخلفيةَ لونها عند سطوع أقل. غيّر فضاء المزج إلى `"srgb"` أو `"oklab"` وقارن نقطة المنتصف.

## المُنشئات

في التواقيع، يختصر `Gamut` القيم `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

يقبل `Color` أسماء ألوان Adwaita/CSS وسلاسل ألوان CSS النصية، مثل `"blue3"` أو `"#3584e4"` أو `"transparent"`. تقع قيم RGB، والتشبع (saturation)، والإضاءة (lightness)، والقيمة (value)، والشفافية (alpha) في النطاق 0..1. قيمتا `a`/`b` في OKLab لهما إشارة؛ أما الكروما (chroma) فهي غير سالبة. وتستخدم الزوايا وحدات مثل `210deg`.

## مزج لونين

تُستدعى على قيمة `Color`:

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount` هو نصيب `other`: القيمة 0 تُرجع `color`، والقيمة 1 تُرجع `other`؛ والقيمة 0.5 تمزجهما في المنتصف. ويجب أن تكون في النطاق 0..1.

يحدد `space` كيفية حساب اللون الوسيط

| القيمة | المعنى |
| --- | --- |
| `"oklab"` | مزج الإضاءة الإدراكية ومحاور اللون؛ وهو الخيار الافتراضي. |
| `"oklch"` | مزج الإضاءة والكروما ودرجة اللون (hue)؛ ويحدد `hue` المسار الزاوي. |
| `"linear-rgb"` | مزج قنوات RGB في الضوء الخطي. |
| `"srgb"` | مزج قنوات RGB المشفرة للعرض مباشرةً. |

بالنسبة للألوان الواقعة خارج نطاق عرض sRGB، يقلل الخيار `gamut="chroma"` الكروما مع الحفاظ على الإضاءة ودرجة اللون، ويقوم `"clip"` بتقييد قنوات RGB، بينما يفشل `"error"`. ينطبق الخيار نفسه على مُنشئات وتعديلات OKLab/OKLCH.

## الضبط والقياس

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

يضبط `Color("blue1").alpha(50%)` العتامة على النصف. يقبل المعامل رقمًا من 0 إلى 1 أو نسبة مئوية من 0% إلى 100%. ويُعد `with_alpha` اسمًا بديلًا.

تستخدم التعديلات الإدراكية فضاء OKLCH. يركّب `over` في الضوء الخطي. تمثل `luminance` السطوع النسبي في الضوء الخطي؛ وتُرجع `contrast` نسبة التباين وتتطلب ألوانًا معتمة. أما `distance` فهي المسافة الإقليدية في OKLab، باستثناء قناة الشفافية (alpha).

## التحويلات

يُرجع كل تابع سجلًا بالحقول المذكورة:

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

تقبل عمليات الألوان الإشارات؛ راجع [المتغيرات](../variables.md). وتستخدم لوحات الخامات قواعد المزج نفسها؛ راجع [الخامات](textures.md).
