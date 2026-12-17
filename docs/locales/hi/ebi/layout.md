# लेआउट

`Box` Ebi का सामान्य-उद्देश्य लेआउट कंटेनर और गोल कोनों वाला आयत है। यह flexbox प्रवाह के साथ चाइल्ड एलिमेंट्स को व्यवस्थित करता है, ओवरफ़्लो होने वाली सामग्री को क्लिप और स्क्रॉल करता है, तथा [टेक्स्ट और फ़ॉन्ट](layout/text.md), [कोड](code.md) और [गणित (TeX)](layout/tex.md) के साथ टाइपोग्राफ़ी, ओवरफ़्लो और आकार-निर्धारण यूटिलिटीज़ साझा करता है।

बॉक्स पर सतह फ़िनिश (`Material.*`) और GPU पिक्सेल `Effect` के लिए [मटेरियल और इफ़ेक्ट्स](graphics/materials-and-effects.md) देखें। इसी प्रवाह मॉडल का उपयोग करके समय में क्रियाओं को व्यवस्थित करने के लिए [एनिमेशन](animation.md) देखें।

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


## चाइल्ड एलिमेंट्स व्यवस्थित करें

एक सामान्य `Box` पारदर्शी होता है, उपलब्ध चौड़ाई भरता है और अपने चाइल्ड एलिमेंट्स को लंबवत क्रम में रखता है। `flex-row` (या `flex`) जोड़ने से क्षैतिज फ़्लेक्स प्रवाह और `flex-col` जोड़ने से लंबवत फ़्लेक्स प्रवाह सक्रिय होता है। स्पष्ट चौड़ाई के बिना फ़्लेक्स कंटेनर अपनी सामग्री के अनुसार सिकुड़ जाता है; पैरेंट की पूरी चौड़ाई लेने के लिए `w-full` जोड़ें।

| यूटिलिटी या एट्रिब्यूट | प्रभाव |
| --- | --- |
| `flex-row` (`flex`), `flex-col` | क्षैतिज या लंबवत फ़्लेक्स दिशा (`flex_direction`)। |
| `gap-8`, `p-16` | चाइल्ड एलिमेंट्स के बीच की दूरी (`gap`) या बॉक्स के भीतर का स्थान (`padding`)। |
| `items-start`, `items-center`, `items-end` | क्रॉस-एक्सिस संरेखण (`align={Align.Center}`)। |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | मुख्य अक्ष पर वितरण (`justify={Justify.SpaceBetween}`)। |
| `grow`, `grow-0`, `shrink`, `shrink-0`, `basis-80`, `flex-1`, `flex-none` | मुख्य अक्ष पर बढ़ोतरी, सिकुड़न और प्रारंभिक आकार (`flex_grow`, `flex_shrink`, `flex_basis`)। |
| `flex-wrap` | स्थान कम पड़ने पर चाइल्ड एलिमेंट्स को अगली पंक्तियों में लपेटता है (`wrap=true`)। |

## आकार, संरेखण और स्थिति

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

- `w-240` और `h-100` आकार को पॉइंट्स में सेट करते हैं। `w-full` और `h-full` पैरेंट के कंटेंट बॉक्स (या शीर्ष स्तर पर कैनवास) के `100%` तक फैलते हैं; फ़्लेक्स पंक्ति में सिकुड़ने से रोकने के लिए `shrink-0` जोड़ें। `w-28%` जैसी प्रतिशत यूटिलिटीज़ भी सीधे टैग पर काम करती हैं।
- `x_align={Align.Center}` और `y_align={Align.End}` किसी एलिमेंट को उसके स्लॉट के भीतर एंकर करते हैं, और `position={[x, y]}` उसे लंबाई या प्रतिशत के अनुसार खिसकाता है।
- `absolute` (`position_mode="absolute"`) पैरेंट के प्रवाह में स्थान आरक्षित किए बिना किसी एलिमेंट को ऊपर रखता है (`relative` डिफ़ॉल्ट है)।
- सीन का बैकड्रॉप रंग सेट करने के लिए `bg(Color("dark5"))` (रिएक्टिव `sig` रंग सहित) कॉल करें; Shrimply में निचले ट्रैक्स के ऊपर पारदर्शी कंपोज़िटिंग के लिए `bg(Color("transparent"))` का उपयोग करें।

## स्टाइल यूटिलिटीज़

XML टैग संक्षिप्त यूटिलिटी एट्रिब्यूट्स स्वीकार करते हैं जो सीधे टाइप्ड एलिमेंट पैरामीटर्स में बदल जाते हैं। स्पष्ट `name={value}` एट्रिब्यूट्स हमेशा यूटिलिटी डिफ़ॉल्ट्स को ओवरराइड करते हैं।

| श्रेणी | यूटिलिटीज़ | इसमें विस्तारित होता है |
| --- | --- | --- |
| सतह प्रीसेट | `card`, `raised`, `pill`, `suggested`, `destructive` | पूर्व-कॉन्फ़िगर किए गए `radius`, `fill` और `padding` (`card` = `card_bg_dark` पर 12pt रेडियस/पैडिंग; `pill` = पूर्ण रेडियस + 8pt पैडिंग)। |
| कोने की त्रिज्या | `rounded-none`, `rounded-sm` (4pt), `rounded` (8pt), `rounded-lg` (12pt), `rounded-xl` (18pt), `rounded-full`, `rounded-N` | पॉइंट्स में `radius` (या `"full"`)। स्क्वार्कल कोनों के लिए `Box` पर `corner_style="continuous"` के साथ संयोजित करें। |
| फ़िल और ग्रेडिएंट्स | `bg-COLOR`, `bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | ठोस `fill` या `LinearGradient`; [रंग और ग्रेडिएंट्स](graphics.md#linear-gradients) देखें। |
| बॉर्डर | `border` (1pt), `border-N`, `border-COLOR` | पॉइंट्स में `border_width` और `border_color`। |
| आकार और स्पेसिंग | `w-N`, `w-N%`, `w-full`, `h-N`, `h-N%`, `h-full`, `basis-N`, `p-N`, `gap-N` | `width`, `height`, `flex_basis`, `padding` और `gap`। |
| टाइपोग्राफ़ी | `text-sm` (12pt), `text-base` (16pt), `text-lg` (20pt), `text-xl` (24pt), `title` (32pt), `text-COLOR` | `font_size` और टेक्स्ट `fill`; [टेक्स्ट और फ़ॉन्ट](layout/text.md) देखें। |
| रैपिंग और ओवरफ़्लो | `whitespace-*`, `wrap-*`, `overflow-*`, `overflow-x-*`, `overflow-y-*` | टेक्स्ट रैपिंग और स्क्रॉल क्लिपिंग नियम। |

## ओवरफ़्लो और स्क्रॉलिंग

चाइल्ड एलिमेंट्स को क्लिप करने और स्क्रॉल ऑफ़सेट्स को एनिमेट करने के लिए `Box` पर `overflow` (या `overflow_x` और `overflow_y`) सेट करें:

- `"auto"`: सामग्री ओवरफ़्लो होने पर स्क्रॉलबार दिखाएँ
- `"scroll"`: हमेशा स्क्रॉलबार दिखाएँ
- `"hidden"`: सामग्री को क्लिप करें और स्क्रॉलबार के बिना प्रोग्रामेटिक रूप से स्क्रॉल करें
- `"visible"`: चाइल्ड एलिमेंट्स को बॉक्स से बाहर फैलने दें (दोनों अक्ष `"visible"` होने चाहिए)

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

दोनों अक्षों के लिए `to`, एक अक्ष के लिए `x` या `y`, या [कोड](code.md) ब्लॉक पर `line` / `range` (1-आधारित पंक्ति संख्याएँ) पास करें। कई व्यूज़ को एक साथ सिंक्रनाइज़ होकर स्क्रॉल करने के लिए उन पर `scroll={offset}` बाइंड करें और `animate(...)` से `offset` को एनिमेट करें।

## अटैचमेंट और लेआउट क्वेरीज़

किसी कॉलआउट, बैज या लेबल को दूसरे एलिमेंट के हिलने, आकार बदलने या घूमने के साथ उससे जुड़ा रखने के लिए `Attach` का उपयोग करें:

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])` लेआउट और रोटेशन के बाद `card` की अक्ष-संरेखित सीमाओं (ओवरफ़्लो होने वाले चाइल्ड एलिमेंट्स को छोड़कर) का उपयोग करके `badge` के निचले-मध्य को `card` के ऊपरी-मध्य से 6 पॉइंट ऊपर रखता है और दोनों एलिमेंट्स को माउंट करता है। सापेक्ष गति के लिए `child.position` को शून्य रखें और `offset` को एनिमेट करें। पैनिंग 2D कैमरे के साथ `Attach` के लाइव डेमो के लिए [2D और 3D सीन](elements/scenes.md#2d-scenes-and-cameras) देखें।

माउंट करने से पहले प्रारंभिक स्थैतिक लेआउट ज्यामिति जांचने के लिए (एनिमेशन ट्रैक्स को छोड़कर):

| फ़ंक्शन | लौटाता है |
| --- | --- |
| `element_bounds(item, within=group)` | कैनवास केंद्र के सापेक्ष `{min, max}` बिंदु। |
| `element_anchor(item, at=[50%, 50%], within=group)` | `item` की सीमाओं पर प्रतिशत एंकर बिंदु। |
| `local_to_world(item, point, within=group)` | `item` के स्थानीय निर्देशांकों (`Box` पर ऊपरी-बाएँ मूल) को कैनवास निर्देशांकों में मैप करता है। |
| `world_to_local(item, point, within=group)` | कैनवास निर्देशांकों से `item` के स्थानीय निर्देशांकों में विपरीत मैपिंग। |

`within` छोड़ने पर `item` का लेआउट अलग से किया जाता है।
