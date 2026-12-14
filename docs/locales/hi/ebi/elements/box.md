# Box और लेआउट

```ebi-demo-open
fn tiles(): List<Element> {
    return [
        <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-purple3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-orange3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-green3/>,
    ]
}

let row_count = 4
let label_height = 15pt
let section_gap = 5pt

fn caption(label: String): Element {
    return <Text text-sm height={label_height} fill="light1">{label}</Text>
}

mut compression = 0
sig row_width = 100% - 42% * compression
sig row_height = 32pt - 6pt * compression
sig column_width = 100% - 18% * compression
sig column_height = row_count * row_height + (row_count - 1) * (label_height + 2 * section_gap)

<Box w-94% h-244 p-10 gap-12 flex-row items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Box w-70% shrink-0 flex-col gap={section_gap}>
        {caption("Fixed gap")}
        <Box width={row_width} height={row_height} p-6 flex-row gap-10 items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space between")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-between items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space around")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-around items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Row growth")}
        <Box width={row_width} height={row_height} p-6 gap-10 flex-row rounded-8 bg-dark3>
            <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>
            <Box basis-48 grow h-full rounded-5 bg-purple3/>
            <Box basis-52 flex_grow={2} h-full rounded-5 bg-orange3/>
            <Box w-26 h-full shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
    <Box grow flex-col gap={section_gap}>
        {caption("Column growth")}
        <Box width={column_width} height={column_height} p-6 gap-6 flex-col items-center rounded-8 bg-dark3>
            <Box w-26 h-18 shrink-0 rounded-5 bg-blue3/>
            <Box w-26 basis-60 grow rounded-5 bg-purple3/>
            <Box w-26 basis-60 flex_grow={2} rounded-5 bg-orange3/>
            <Box w-26 h-18 shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
</Box>

wait(450ms)
animate(compression, to=1, duration=1100ms, ease="smootherstep")
wait(450ms)
animate(compression, to=0, duration=1100ms, ease="smootherstep")
```

जैसे-जैसे बॉक्स का आकार बदलता है, `gap-10` पहली पंक्ति की टाइलों को 10 पॉइंट की दूरी पर
रखता है। `justify-between` उपलब्ध स्थान को टाइलों के बीच बाँट देता है।
`justify-around` के साथ, बाहरी अंतराल टाइलों के बीच के अंतराल से आधे चौड़े होते हैं।

ग्रोथ उदाहरणों में, नीली और हरी टाइलें `shrink-0` की मदद से अपने मुख्य अक्ष का आकार
बरकरार रखती हैं। बैंगनी और नारंगी टाइलें अपने `basis-*` आकार से शुरू होती हैं और जगह कम
पड़ने पर सिकुड़ जाती हैं। बढ़ने के लिए अतिरिक्त जगह मिलने पर, नारंगी टाइल बैंगनी टाइल की
तुलना में दोगुना अतिरिक्त स्थान लेती है। इससे पंक्ति में चौड़ाई और स्तंभ में ऊँचाई बदलती है।

क्रियाएँ कब चलें यह तय करने के लिए [Animation](../animation.md) का उपयोग करें। इसके
गैप और पैडिंग अवधि (ड्यूरेशन) का उपयोग करते हैं।

## चाइल्ड एलिमेंट्स व्यवस्थित करें

डिफ़ॉल्ट रूप से `Box` पारदर्शी होता है और अपने चाइल्ड एलिमेंट्स को लंबवत (वर्टिकल) रूप से
स्टैक करता है। एक सादा `Box` उपलब्ध चौड़ाई भरता है और अपनी ऊँचाई अपने चाइल्ड एलिमेंट्स
से लेता है। क्षैतिज फ़्लो के लिए `flex-row` या लंबवत फ्लेक्स फ़्लो के लिए `flex-col` का
उपयोग करें। बिना चौड़ाई वाला फ्लेक्स बॉक्स उपलब्ध चौड़ाई के भीतर अपनी सामग्री के अनुसार
फ़िट होता है। उस पूरे स्थान को भरने के लिए `w-full` जोड़ें।

| उपयोगी एट्रिब्यूट्स | प्रभाव |
| --- | --- |
| `gap-8`, `p-16` | चाइल्ड एलिमेंट्स के बीच या सामग्री के चारों ओर स्थान जोड़ें। |
| `items-start`, `items-center`, `items-end` | फ़्लो के आर-पार (क्रॉस एक्सिस पर) चाइल्ड एलिमेंट्स को अलाइन करें। |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | फ़्लो की दिशा में चाइल्ड एलिमेंट्स को वितरित करें। |
| `grow`, `shrink`, `basis-80` | नियंत्रित करें कि कोई चाइल्ड उपलब्ध स्थान का उपयोग कैसे करता है। |
| `flex-wrap` | चाइल्ड एलिमेंट्स के लिए जगह कम पड़ने पर नई पंक्ति या स्तंभ शुरू करें। |

## एलिमेंट्स का आकार और स्थान तय करें

```ebi-demo-open
fn tile(width: Length, color: Color): Element {
    return <Box width={width} h-26 shrink-0 rounded-5 fill={color}/>
}

mut wrap_width = 100%

<Box w-94% p-12 gap-7 flex-col items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Text text-sm fill="light1">Fixed, growing, and percentage widths</Text>
    <Box w-full h-42 p-6 gap-6 flex-row rounded-8 bg-dark3>
        <Box w-66 h-full shrink-0 rounded-5 bg-blue4 flex-row items-center justify-center>
            <Text text-sm fill="light1">66pt</Text>
        </Box>
        <Box basis-48 grow h-full rounded-5 bg-purple4 flex-row items-center justify-center>
            <Text text-sm fill="light1">Grow</Text>
        </Box>
        <Box w-28% h-full rounded-5 bg-green5 flex-row items-center justify-center>
            <Text text-sm fill="light1">28%</Text>
        </Box>
    </Box>
    <Text text-sm fill="light1">Wrapping fixed-width tiles</Text>
    <Box width={wrap_width} p-6 gap-6 flex-row flex-wrap rounded-8 bg-dark3>
        {tile(50pt, Color("blue3"))}
        {tile(66pt, Color("purple3"))}
        {tile(42pt, Color("orange3"))}
        {tile(58pt, Color("green3"))}
        {tile(46pt, Color("red3"))}
        {tile(62pt, Color("yellow3"))}
    </Box>
</Box>

wait(600ms)
animate(wrap_width, to=55%, duration=900ms, ease="smootherstep")
wait(600ms)
animate(wrap_width, to=100%, duration=900ms, ease="smootherstep")
```

पहली टाइल अपनी 66-पॉइंट चौड़ाई बनाए रखती है। दूसरी 48-पॉइंट के आधार (basis) से शुरू होती
है और खाली स्थान में फैलती है। तीसरी पंक्ति की सामग्री चौड़ाई के 28% से शुरू होती है।
दूसरी पंक्ति में, कंटेनर के संकरा होने पर `flex-wrap` टाइलों को नई पंक्तियों में ले जाता है।

पॉइंट्स में आकार सेट करने के लिए `w-240` या `h-100` का उपयोग करें। Tailwind की तरह,
`w-full` असल में `width={100%}` का संक्षिप्त रूप है। यह पैडिंग के बाद पैरेंट की सामग्री
चौड़ाई, या शीर्ष-स्तरीय एलिमेंट के लिए कैनवास की चौड़ाई का उपयोग करता है। किसी फ्लेक्स
पंक्ति में यह सिबलिंग एलिमेंट्स के साथ स्थान साझा करने के लिए सिकुड़ सकता है। जब आइटम को
अपनी पूरी चौड़ाई बनाए रखनी हो, तो `shrink-0` का उपयोग करें।

अन्य प्रतिशत के लिए `width={60%}` का उपयोग करें या पैरेंट की निर्धारित ऊँचाई भरने के लिए
`h-full` का उपयोग करें। स्पष्ट रूप से दिए गए एट्रिब्यूट्स यूटिलिटीज़ को ओवरराइड करते हैं।

एलिमेंट को स्वयं अलाइन करने के लिए `x_align={Align.Center}` या `y_align={Align.End}`
का उपयोग करें। `position={[x, y]}` इसे ऑफ़सेट करता है। `absolute` वाला चाइल्ड फ़्लो में
जगह घेरे बिना सिबलिंग्स के ऊपर ओवरले हो सकता है। क्लिप किए गए, स्क्रॉल करने योग्य बॉक्स के
लिए [स्क्रॉलिंग](#scrolling) देखें।

## सरफेस मटेरियल

`Box` अपने सामान्य लेआउट एट्रिब्यूट्स के साथ `material` भी स्वीकार करता है।
`corner_style="continuous"` प्रत्येक सीधी भुजा से कोने में होने वाले संक्रमण को अधिक
मुलायम बनाता है।

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("yellow1").alpha(24%))
let press_example = <Box w-full h-108 rounded-18 corner_style="continuous" fill="purple5"/>
let highlight = sheen(sweep = sweep, shade = Color("dark4"), shine = Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Press ripple</Text>
        {press_example}
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader = highlight)}/>
    </Box>
</Box>

<Animation flow="parallel">
    {press_example.ripple(tint = Color("purple1").alpha(85%), origin = [0.27, 0.58], grain = 0.65)}
    {animate(progress, to = 1, duration = 1.8s, ease = "linear")}
</Animation>
wait(350ms)
```

- `Material.glass` उसी लेयर में पहले की गई ड्रॉइंग का सैंपल लेता है। यह बैकड्रॉप को
  अपवर्तित (रिफ़्रैक्ट) और ब्लर करता है। चमकदार किनारा और गहरा बेवल टिंट किए गए बैकड्रॉप
  की चमक के अनुसार प्रतिक्रिया देते हैं। पॉइंट्स में गॉसियन स्टैंडर्ड डेविएशन के लिए `blur`
  और पॉइंट्स में अधिकतम झुकाव के लिए `refraction` सेट करें। टिंट की तीव्रता समायोजित करने
  के लिए उसके अल्फ़ा (alpha) को बदलें।
- `Material.shader` सीधे बॉक्स की सतह पर एक GPU फ़ंक्शन चलाता है। बाइंड किया गया `sig`
  आर्ग्युमेंट सिग्नल के बदलने पर शेडर को अपडेट करता है। `ShaderContext` फ़ील्ड्स के लिए
  [GPU फ़ंक्शंस](../functions.md#gpu-functions) देखें।

### पेपर

`Material.paper` एक चिकनी शीट पर बारीक रेशे और हल्का ग्रेडिएंट नॉइज़ दिखाता है। शीट के
मूल रंग के लिए `color`, टेक्सचर की तीव्रता के लिए 0 से 1 के बीच `grain`, और टेक्सचर का
आकार तय करने के लिए 0.01 से 100 के बीच `scale` सेट करें। यह फ़िनिश अपने बॉक्स के साथ
हिलता और घूमता है।

दोहराने योग्य पैटर्न के लिए `seed` को एक पूर्णांक पर सेट करें। दशमलव (फ़्रैक्शनल) सीड
आस-पास के पैटर्न को मिलाते हैं। नीचे दिया गया नीला पेपर `seed` को 0 से 2 और वापस 0 तक
एनिमेट करता है।

```ebi-demo-open
let white = Material.paper()
let blue = Color("blue1")
mut seed = 0
sig blue_paper = Material.paper(color = blue, seed = seed)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Paper</Text>
        <Box w-full h-144 rounded-4 material={white}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Blue paper</Text>
        <Box w-full h-144 rounded-4 material={blue_paper}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-144 rounded-4 material={Material.eggshell(color = blue)}/>
    </Box>
</Box>

animate(seed, to = 2, duration = 3s, ease = "linear")
animate(seed, to = 0, duration = 3s, ease = "linear")
```

### एगशेल

`Material.eggshell` सतह को एक बारीक, दानेदार फ़िनिश देता है जिसके दानों के नीचे हल्का
टोनल बदलाव होता है। दायाँ स्वैच अपने बगल वाले पेपर के समान ही नीले रंग का उपयोग करता है।
एगशेल वही `color`, `grain`, और `scale` नियंत्रण स्वीकार करता है।

### मार्बल

`Material.marble` हल्की नसों (वेन्स) वाला पत्थर बनाता है। `color` और `vein` डिफ़ॉल्ट
रूप से Adwaita `light1` और `light5` होते हैं। `contrast` 0 से 1 के बीच नसों की तीव्रता
तय करता है और डिफ़ॉल्ट रूप से 0.35 होता है। `scale` 0.01 से 100 के बीच पैटर्न का आकार
सेट करता है, जहाँ बड़े मान अधिक चौड़ा अंतराल देते हैं। बॉक्स के हिलने या घूमने पर नसें
बॉक्स से जुड़ी रहती हैं।

```ebi-demo-open
let cool = Material.marble(color = Color("blue1"), vein = Color("blue5"), contrast = 0.65)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-128 rounded-8 material={Material.marble()}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Blue marble</Text>
        <Box w-full h-128 rounded-8 material={cool}/>
    </Box>
</Box>
```

### हैचेस

`Material.hatches` बॉक्स के फ़िल के ऊपर बारीक स्याही के स्ट्रोक्स के ओवरलैपिंग बंडल
बनाता है। डिफ़ॉल्ट रूप से यह प्रति 100 पॉइंट में 50 स्ट्रोक्स बनाता है, जिनमें से प्रत्येक
0.45 पॉइंट चौड़ा होता है और `45deg` के आसपास अलग-अलग दिशाओं में होता है। अंतराल बदलने के
लिए `density`, मोटाई के लिए `width`, और बंडलों का आकार बदलने के लिए `length` बदलें।
`roughness` 0 से 1 के बीच स्ट्रोक्स की दिशाओं में विविधता लाता है। दिशाओं के केवल एक सेट
के लिए `crosshatch = false` सेट करें।

```ebi-demo-open
let ink = Color("dark4").alpha(72%)
<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-128 rounded-8 fill="light2" material={Material.hatches(color = ink)}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">One main angle</Text>
        <Box w-full h-128 rounded-8 fill="light2"
            material={Material.hatches(color = ink, crosshatch = false)}/>
    </Box>
</Box>
```

## रिपल इफेक्ट्स

`box.ripple()` किसी बॉक्स के ऊपर एक अस्थायी प्रेस वेव चलाता है। यह `origin` से शुरू होता
है, जो डिफ़ॉल्ट रूप से केंद्र होता है। ऊपरी बाएँ कोने के लिए `[0, 0]` या निचले दाएँ कोने
के लिए `[1, 1]` का उपयोग करें। रंग बदलने के लिए `tint` और किनारों की चमकदार कणिकाएँ हटाने
के लिए `grain=0` सेट करें।

डिफ़ॉल्ट इफेक्ट `825ms` तक चलता है, जिसमें Android का `fast_out_slow_in` प्रेस और लीनियर
रिलीज़ होता है। दोनों चरणों को स्केल करने के लिए `duration` सेट करें, या पूरे इफेक्ट के
दौरान वेव को नियंत्रित करने के लिए `ease` दें। ईज़िंग कोई नाम जैसे `"linear"` या एक स्केलर
[Curve](../types/curves.md) हो सकती है जो सामान्यीकृत समय को 0 से 1 तक वेव की प्रगति पर
मैप करती है।

## स्क्रॉलिंग

चाइल्ड एलिमेंट्स को क्लिप करने और स्क्रॉल स्थिति को एनिमेट करने के लिए किसी `Box` पर
`overflow` (या `overflow_x` और `overflow_y`) सेट करें:

- `"auto"` — जब सामग्री ओवरफ़्लो हो तो स्क्रॉलबार दिखाएँ
- `"scroll"` — हमेशा स्क्रॉलबार दिखाएँ
- `"hidden"` — सामग्री को क्लिप करें और प्रोग्राम के ज़रिए स्क्रॉल करें
- `"visible"` — चाइल्ड एलिमेंट्स को बॉक्स के बाहर तक फैलने दें (दोनों अक्षों का `"visible"` होना आवश्यक है)

```ebi-demo-open
fn Row(label: String, color: String): Element {
    return <Box shrink-0 p-12 rounded-lg fill={Color(color)}>
        <Text text-lg>{label}</Text>
    </Box>
}

let viewport = <Box w-54% h-52% flex-col p-10 gap-8 rounded-xl bg-card_bg_dark
    overflow-y-auto x_align={Align.Center} y_align={Align.Center}>
    {Row("01 · Start", "blue4")}
    {Row("02 · Keep going", "purple4")}
    {Row("03 · Almost there", "green5")}
    {Row("04 · End", "orange5")}
</Box>
viewport
wait(400ms)
viewport.scroll_to(y=100%, duration=1.3s, ease="smootherstep")
wait(400ms)
viewport.scroll_to(y=0%, duration=1.3s, ease="smootherstep")
```

```ebi-signature
view.scroll_to(
    to?: List<Length, 2> | List<Percent, 2>,
    x?: Length | Percent, y?: Length | Percent,
    line?: Number, range?: CodeRange,
    align: "nearest" | "start" | "center" | "end" = "nearest",
    duration: Duration = 300ms, ease: Easing = "spring"
): Animation
```

दोनों अक्षों के लिए `to`, किसी एक अक्ष के लिए `x` या `y`, या [कोड](../code.md) के साथ
`line` / `range` का उपयोग करें (लाइन संख्या 1 से शुरू होती है)। कई व्यूज़ को एक साथ सिंक
में स्क्रॉल करने के लिए उन पर `scroll={offset}` सेट करें और `animate(...)` के साथ
`offset` को एनिमेट करें।
