# रंग और ग्रेडिएंट

Ebi अनुभवात्मक (perceptual) और डिस्प्ले रंग स्थानों (color spaces) में रंगों को दर्शाता है और तत्वों को या तो ठोस `Color` मानों या मल्टी-स्टॉप `LinearGradient` फ़िल से रंगता है।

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

## रंग कंस्ट्रक्टर

नीचे दिए गए सिग्नेचर में, `Gamut` का अर्थ `"chroma" | "clip" | "error"` है।

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` Adwaita पैलेट नाम (`blue1`–`blue5`, `green1`–`green5`, `yellow1`–`yellow5`, `orange1`–`orange5`, `red1`–`red5`, `purple1`–`purple5`, `brown1`–`brown5`, `light1`–`light5`, `dark1`–`dark5`), CSS रंग नाम, `"#3584e4"` जैसी हेक्स स्ट्रिंग और `"transparent"` स्वीकार करता है। RGB चैनल, सैचुरेशन, लाइटनेस, वैल्यू और अल्फ़ा `0..1` की सीमा में होते हैं। OKLab `a`/`b` चिह्नित (signed) होते हैं, क्रोमा गैर-ऋणात्मक होता है, और कोणों के लिए `210deg` जैसी इकाइयों का उपयोग होता है।

## रंगों का मिश्रण

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount`, `0..1` की सीमा में `other` का हिस्सा है (`0` `color` लौटाता है, `1` `other` लौटाता है)।

| `space` | इंटरपोलेशन |
| --- | --- |
| `"oklab"` | अनुभवात्मक लाइटनेस और विपरीत रंग अक्ष (डिफ़ॉल्ट)। |
| `"oklch"` | अनुभवात्मक लाइटनेस, क्रोमा और ह्यू (`hue` चाप की दिशा चुनता है)। |
| `"linear-rgb"` | भौतिक रैखिक-प्रकाश (linear-light) RGB चैनल। |
| `"srgb"` | डिस्प्ले-एन्कोडेड sRGB चैनल। |

गैमट से बाहर के परिणामों के लिए, `gamut="chroma"` लाइटनेस और ह्यू को बनाए रखते हुए क्रोमा कम करता है, `"clip"` RGB चैनलों को क्लैंप करता है, और `"error"` विफल हो जाता है।

## समायोजन और रूपांतरण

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

- `alpha` (उपनाम `with_alpha`) `0..1` या `0%..100%` स्वीकार करता है।
- `with_lightness`, `with_chroma`, `with_hue` और `rotate_hue` OKLCH में काम करते हैं।
- `over` रैखिक प्रकाश में कम्पोज़िट करता है; `luminance` सापेक्ष रैखिक-प्रकाश चमक लौटाता है; `contrast` दो अपारदर्शी रंगों के बीच कंट्रास्ट अनुपात लौटाता है; `distance` यूक्लिडियन OKLab दूरी लौटाता है (अल्फ़ा को छोड़कर)।

`color.to_rgb()`, `color.to_hsl()`, `color.to_hsv()`, `color.to_oklab()`, या `color.to_oklch()` के साथ किसी `Color` को चैनल रिकॉर्ड में बदलें।

## रैखिक ग्रेडिएंट

जो तत्व `fill` स्वीकार करते हैं (`Box`, `Text`, `Path`, `Icon`) वे या तो टैग यूटिलिटीज़ के माध्यम से या स्पष्ट `fill={LinearGradient(...)}` के ज़रिए `LinearGradient` भी स्वीकार करते हैं।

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

- या तो दो अंत बिंदु (`from` और `to`) पास करें या `0..1` में `offset` के साथ एक क्रमबद्ध `stops` सूची पास करें (दोनों नहीं)। `0deg` दाईं ओर इंगित करता है और दक्षिणावर्त बढ़ता है (`90deg` नीचे की ओर इंगित करता है)।
- XML टैग पर, एक दिशा यूटिलिटी (`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` या `bg-gradient-to-*`) को `from-COLOR`, वैकल्पिक `via-COLOR` और वैकल्पिक `to-COLOR` के साथ संयोजित करें।
- `from-N%`, `via-N%` और `to-N%` (`from <= via <= to`) के साथ स्टॉप की स्थिति तय करें। `to-COLOR` को छोड़ने पर रंग पिछले स्टॉप की पारदर्शी प्रति में सुचारू रूप से फीका पड़ जाता है। ग्रेडिएंट यूटिलिटीज़ और स्पष्ट `fill=` को एक ही टैग पर संयोजित नहीं किया जा सकता।
