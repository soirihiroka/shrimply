# फ़ंक्शन

किसी फ़ंक्शन को टाइप्ड पैरामीटर और एक रिटर्न टाइप दें, फिर उसे नाम से या [XML टैग सिंटैक्स](syntax.md#xml-tag-syntax) के साथ कॉल करें।

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

जेनेरिक फ़ंक्शन टाइप पैरामीटर डिफ़ॉल्ट (`<T = Data>`) और प्रतिबंधों (`<T: Numeric>`) का समर्थन करते हैं। टाइप आर्ग्यूमेंट को घोषणा के क्रम में पास करें या उन्हें नाम से दें, जैसे `choose<Right = String>(...)`। पोज़िशनल आर्ग्यूमेंट नामित आर्ग्यूमेंट से पहले आते हैं। जो टाइप आर्ग्यूमेंट आप छोड़ देते हैं, उसका अनुमान अभी भी लगाया जा सकता है या उसका घोषित डिफ़ॉल्ट उपयोग किया जा सकता है। जेनेरिक टाइप उपनाम (aliases) भी नामित आर्ग्यूमेंट स्वीकार करते हैं।

## शुद्ध फ़ंक्शन और क्षमताएँ

फ़ंक्शन डिफ़ॉल्ट रूप से शुद्ध (pure) होते हैं: वे अपने आर्ग्यूमेंट, अपरिवर्तनीय बाहरी `let` मान और शुद्ध हेल्पर फ़ंक्शन पढ़ सकते हैं, तथा स्थानीय अस्थायी वेरिएबल को बदल सकते हैं। बाहरी स्टेट को पढ़ने या लिखने, लाइव सिग्नल लेने, या बाहरी रीड करने के लिए घोषणा पर स्पष्ट क्षमताओं (capabilities) की आवश्यकता होती है:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` म्यूटेबल पैरामीटर और दृश्यमान लेखन (observable writes) की अनुमति देता है।
- `sig` लाइव सिग्नल पैरामीटर और सिग्नल रिटर्न की अनुमति देता है।
- `ref` बाहरी म्यूटेबल/सिग्नल स्टेट या बाहरी संसाधनों को पढ़ने की अनुमति देता है।

क्षमताएँ फ़ंक्शन के टाइप का हिस्सा होती हैं (जैसे `fn (value: Number): Number` या `fn<ref> (): Number`), और कॉलर को अपने कॉल किए गए फ़ंक्शन द्वारा आवश्यक प्रत्येक क्षमता की अनुमति देनी होती है। बूलियन `assert(condition, message=...)` और रीड-ओनली डेटा क्वेरीज़ शुद्ध होती हैं।

## सिग्नल पैरामीटर और रिटर्न

एक सामान्य पैरामीटर कॉल के समय वर्तमान मान का सैंपल लेता है। मानों को लाइव रखने के लिए पैरामीटर और रिटर्न टाइप को `sig` से चिह्नित करें (और फ़ंक्शन को `<sig>` क्षमता दें):

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

एक `sig` पैरामीटर स्थिरांक (constants) भी स्वीकार करता है। लाइव सूची लौटाने के लिए `: sig List<Number>` लिखें।

## अनाम फ़ंक्शन

अनाम फ़ंक्शन (Anonymous functions) उसी टाइप्ड पैरामीटर और रिटर्न सिंटैक्स का उपयोग करते हैं तथा लेक्सिकल बाइंडिंग को कैप्चर करते हैं:

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## पार्शियल एप्लिकेशन

शेष पैरामीटर के लिए एक नया फ़ंक्शन बनाने हेतु सिंगल-क्लॉज़ फ़ंक्शन में एक या अधिक नामित आर्ग्यूमेंट दें जबकि कम से कम एक आवश्यक आर्ग्यूमेंट खुला छोड़ दें। Ebi बाइंड किए गए आर्ग्यूमेंट की तुरंत टाइप-जाँच करता है। जैसे ही सभी आवश्यक आर्ग्यूमेंट प्रदान कर दिए जाते हैं, Ebi फ़ंक्शन को कॉल करता है और छोड़े गए किसी भी वैकल्पिक पैरामीटर को उसके डिफ़ॉल्ट मान से भर देता है।

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

सामान्य बाउंड आर्ग्यूमेंट का सैंपल पार्शियल फ़ंक्शन बनाते समय लिया जाता है, जबकि बाउंड `sig` पैरामीटर लाइव रहते हैं। पार्शियल फ़ंक्शन को आर्ग्यूमेंट के रूप में पास किया जा सकता है, लौटाया जा सकता है, रिकॉर्ड या सूचियों में संग्रहीत किया जा सकता है, या [GPU फ़ंक्शन](#gpu-functions) में पास किया जा सकता है।

## गार्डेड फ़ंक्शन क्लॉज़

कोई फ़ंक्शन स्ट्रिंग लिटरल या संख्यात्मक परिशोधन (numeric refinements) द्वारा चुने जाने वाले कई असंयुक्त (disjoint) क्लॉज़ घोषित कर सकता है:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int`, `Number` का एक पूर्णांक परिशोधन है। तुलनाओं के लिए मेल खाने वाली इकाइयों की आवश्यकता होती है (जैसे `Duration <= 1s`)। क्लॉज़ के डोमेन सिद्ध रूप से असंयुक्त होने चाहिए—ओवरलैप होने वाले क्लॉज़ स्रोत क्रम से हल होने के बजाय कंपाइल त्रुटि देते हैं।

## फ़ंक्शन डॉक्यूमेंटेशन

किसी फ़ंक्शन को डॉक्यूमेंट करने के लिए उसकी घोषणा के ठीक ऊपर लगातार `#` या `##` कमेंट पंक्तियाँ रखें। लैंग्वेज सर्वर हॉवर, कम्प्लीशन और सिग्नेचर हेल्प में Markdown सारांश रेंडर करता है। पैरामीटर के लिए `@param`, परिणाम के लिए `@returns`, और उदाहरणों के लिए `@example` का उपयोग करें:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

प्रत्येक क्लॉज़ का वर्णन करने के लिए ओवरलोड क्लॉज़ के ऊपर अलग-अलग डॉक कमेंट लिखें।

## GPU फ़ंक्शन

एक Ebi फ़ंक्शन जो `ctx: ShaderContext` लेता है और `Color` लौटाता है, वह `ShaderTexture` या `Material.shader` के माध्यम से प्रति टेक्सल GPU पर चल सकता है। नाम से यूनिफ़ॉर्म और लाइव `sig` पैरामीटर बाइंड करने के लिए [पार्शियल एप्लिकेशन](#partial-application) का उपयोग करें:

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = plasma_shader)}/>
    </Box>
</Box>
animate(progress, to = 1, duration = 6s, ease = "linear")
```

### `ShaderContext` और समर्थित सबसेट

- `ctx.u`, `ctx.v`, और `ctx.uv` ऊपर-बाएँ कोने से नॉर्मलाइज़्ड निर्देशांक (coordinates) देते हैं।
- `ctx.resolution` पिक्सेल में टेक्सचर का आकार देता है, `ctx.aspect` चौड़ाई को ऊँचाई से विभाजित करके प्राप्त होता है, और `ctx.dpi` व्यूपोर्ट DPI देता है।
- बाउंड आर्ग्यूमेंट टाइप-चेक्ड रहते हैं; बाउंड `sig` पैरामीटर का हर फ़्रेम पर सैंपल लिया जाता है और GPU टेक्सचर अपने-आप अपडेट होता है।
- `Image` फ़्रेम के पिक्सेल आयामों से मेल खाने के लिए `ShaderTexture` पर `size` छोड़ दें, या निश्चित-रिज़ॉल्यूशन वाले [टेक्सचर](types/textures.md) के लिए `size` पास करें।
- समर्थित बाउंड इनपुट टाइप: इकाई-रहित `Number`, `Bool`, `Color`, और निश्चित-आकार की संख्यात्मक सूचियाँ।
- समर्थित बॉडी कंस्ट्रक्ट: अंकगणित, तुलनाएँ, `let`, `if`, `return`, कॉन्स्टेंट लिस्ट इंडेक्सिंग, `Rgb`, लिटरल `Color`, RGB चैनल रीड, समर्थित गणित फ़ंक्शन, और शुद्ध हेल्पर फ़ंक्शन के सीधे कॉल। GPU मूल्यांकन 32-बिट फ़्लोट्स का उपयोग करता है; नॉर्मलाइज़्ड परिमित (finite) रंग चैनल लौटाएँ।

### CPU और GPU पर गणित

सामान्य Ebi कोड तथा टेक्सचर, मटेरियल, वर्टेक्स और फ़्रैगमेंट शेडर समान स्केलर और वेक्टर ऑपरेशंस साझा करते हैं। स्केलर ऑपरेशंस में `fract`, `lerp`, `smoothstep`, `clamp`, और त्रिकोणमिति शामिल हैं। वेक्टर ऑपरेशंस में `dot`, `norm`, `normalize`, और `cross` शामिल हैं। शेडर वेक्टर के लिए दो से चार संख्याओं की निश्चित-लंबाई वाली सूचियों और `cross` के लिए तीन संख्याओं का उपयोग करें। शून्य वेक्टर को नॉर्मलाइज़ करने पर शून्य प्राप्त होता है।

दोनों ग्रेडिएंट नॉइज़ फ़ंक्शन दो-एलिमेंट वाला `List<Number, 2>` लेते हैं और `[value, dx, dy]` लौटाते हैं, जहाँ `dx` और `dy` इनपुट निर्देशांकों के सापेक्ष विश्लेषणात्मक आंशिक अवकलज (analytic partial derivatives) हैं। इनका उपयोग सामान्य Ebi कोड तथा मेश वर्टेक्स और फ़्रैगमेंट शेडर में करें।

| फ़ंक्शन | लैटिस और इंटरपोलेशन |
| --- | --- |
| `perlin_noise([x, y])` | वर्गाकार लैटिस पर क्विंटिक इंटरपोलेशन के साथ बेहतर Perlin नॉइज़। |
| `simplex_noise([x, y])` | त्रिभुजाकार लैटिस पर रेडियल फ़ॉलऑफ़ के साथ Simplex ग्रेडिएंट नॉइज़। |

### WGSL एक्सपोर्ट करें

`shader_wgsl(shader = ripple_shader)` बिना GPU पास चलाए जनरेट किया गया WGSL कंप्यूट स्रोत लौटाता है। एक WebGPU होस्ट ग्रुप 0 बाइंडिंग 0 पर एक RGBA8 स्टोरेज टेक्सचर बाइंड करता है और 8×8 वर्कग्रुप्स में डिस्पैच करता है। बाइंडिंग 1 एक रीड-ओनली पैक्ड 32-बिट फ़्लोट बफ़र है जो DPI से शुरू होता है और उसके बाद जनरेट किए गए स्रोत में नामित ऑफ़सेट पर बाउंड आर्ग्यूमेंट आते हैं (`Bool` 0/1 का उपयोग करता है; `Color` स्ट्रेट sRGBA चैनल का उपयोग करता है)।
