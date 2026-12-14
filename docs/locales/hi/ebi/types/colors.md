# रंग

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

बीच का स्वैच दोनों स्थिर रंगों के बीच बदलता है। वही सिग्नल कम लाइटनेस पर पृष्ठभूमि को
उसका रंग देता है। मिश्रण स्थान को `"srgb"` या `"oklab"` में बदलें और मध्यबिंदु की
तुलना करें।

## कंस्ट्रक्टर

सिग्नेचर में `Gamut` का अर्थ `"chroma" | "clip" | "error"` का संक्षिप्त रूप है।

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` Adwaita/CSS नामों और CSS रंग स्ट्रिंग को स्वीकार करता है, जैसे `"blue3"`,
`"#3584e4"` या `"transparent"`। RGB, सैचुरेशन, लाइटनेस, वैल्यू और अल्फ़ा 0..1 की
सीमा में होते हैं। OKLab `a`/`b` चिह्नित (signed) होते हैं; क्रोमा गैर-ऋणात्मक होता
है। कोणों के लिए `210deg` जैसी इकाइयों का उपयोग होता है।

## दो रंगों का मिश्रण

किसी `Color` मान पर कॉल करें:

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount`, `other` का हिस्सा तय करता है: 0 `color` लौटाता है, 1 `other` लौटाता है;
0.5 ठीक बीच में मिलाता है। यह 0..1 के बीच होना चाहिए।

`space` चुनता है कि मध्यवर्ती रंग की गणना कैसे की जाए

| मान | अर्थ |
| --- | --- |
| `"oklab"` | अनुभवात्मक लाइटनेस और रंग अक्षों को मिलाएँ; यही डिफ़ॉल्ट है। |
| `"oklch"` | लाइटनेस, क्रोमा और ह्यू को मिलाएँ; `hue` कोणीय पथ चुनता है। |
| `"linear-rgb"` | रैखिक प्रकाश (linear light) में RGB चैनलों को मिलाएँ। |
| `"srgb"` | एन्कोड किए गए डिस्प्ले RGB चैनलों को सीधे मिलाएँ। |

डिस्प्ले sRGB से बाहर के रंगों के लिए, `gamut="chroma"` लाइटनेस और ह्यू को बनाए रखते
हुए क्रोमा कम करता है, `"clip"` RGB चैनलों को क्लैंप करता है, और `"error"` विफल हो
जाता है। यही विकल्प OKLab/OKLCH कंस्ट्रक्टर और समायोजनों पर भी लागू होता है।

## समायोजन और मापन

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

`Color("blue1").alpha(50%)` अपारदर्शिता (opacity) को आधा कर देता है। यह तर्क 0 से
1 के बीच की संख्या या 0% से 100% के बीच का प्रतिशत लेता है। `with_alpha` इसका उपनाम
(alias) है।

अनुभवात्मक समायोजन OKLCH का उपयोग करते हैं। `over` रैखिक प्रकाश में कम्पोज़िट करता
है। `luminance` सापेक्ष रैखिक-प्रकाश चमक है; `contrast` कंट्रास्ट अनुपात लौटाता है
और इसके लिए अपारदर्शी (opaque) रंग आवश्यक हैं।
`distance` अल्फ़ा को छोड़कर यूक्लिडियन OKLab दूरी है।

## रूपांतरण

प्रत्येक विधि सूचीबद्ध फ़ील्ड वाला एक रिकॉर्ड लौटाती है:

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

रंग संचालन सिग्नल स्वीकार करते हैं; देखें [चर (Variables)](../variables.md)। टेक्सचर
पैलेट भी उन्हीं मिश्रण नियमों का उपयोग करते हैं; देखें [टेक्सचर](textures.md)।
