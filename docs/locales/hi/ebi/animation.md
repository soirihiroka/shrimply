# एनिमेशन

Ebi समय में एनिमेशन का लेआउट ठीक वैसे ही करता है जैसे [Box](elements/box.md) स्थान (space) में एलिमेंट का लेआउट करता है। एक `Animation` अपने चिल्ड्रन को शेड्यूल करता है। इसके `gap`, `padding`, और `margin` अवधि (जैसे `250ms`) लेते हैं, जबकि आकृतियाँ अपनी स्थिति के लिए पॉइंट्स या प्रतिशत का उपयोग करती रहती हैं।

```ebi-demo-open
fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} font_weight={650} fill="light1" position={[x, 37%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let rise = [0%, -44%]
let fall = [0%, 44%]

fn bob(item: Element, leg: Duration): Animation {
    return <Animation flow="sequence">
        {item.shift(rise, duration=leg, ease="smootherstep")}
        {item.shift(fall, duration=leg, ease="smootherstep")}
    </Animation>
}

fn square(x: Percent, color: Color): Element {
    return <Box w-32 h-32 rounded-6 fill={color} position={[x, 16%]}
        x_align={Align.Center} y_align={Align.Center} />
}

let blue = square(-33%, Color("blue3"))
let violet = square(-11%, Color("purple3"))
let orange = square(11%, Color("orange2"))
let green = square(33%, Color("green3"))

<Animation>
    {caption(-33%, "Parallel")}
    {caption(-11%, "Sequence")}
    {caption(11%, "Offset")}
    {caption(33%, "Repeat")}
    {blue}{violet}{orange}{green}
</Animation>

<Animation duration={3s}>
    <Animation flow="parallel">
        {bob(blue, 950ms)}
        {blue.rotate_to(180deg, duration=1.9s, ease="linear")}
    </Animation>
    <Animation flow="sequence" padding={150ms} gap={180ms}>
        {violet.shift(rise, duration=650ms, ease="smootherstep")}
        <Animation margin_start={150ms}>
            {violet.rotate_to(180deg, duration=650ms, ease="linear")}
        </Animation>
        {violet.shift(fall, duration=650ms, ease="smootherstep")}
    </Animation>
    <Animation position_mode="absolute" offset={750ms}>
        {bob(orange, 650ms)}
    </Animation>
    {bob(green, 350ms).repeat(4)}
</Animation>
```

नीले और बैंगनी वर्गों की गति और घूर्णन क्रियाएँ अलग-अलग हैं। नीला वर्ग एक ही समय में ऊपर-नीचे चलता है और घूमता है। बैंगनी वर्ग ऊपर उठता है, गैप और घूर्णन के शुरुआती मार्जिन के लिए रुकता है, अपनी जगह पर घूमता है, और फिर नीचे लौट आता है। नारंगी वर्ग `750ms` पर शुरू होता है, और हरा वर्ग चार छोटे चक्र चलाता है। बैंगनी वर्ग के `gap` को `0ms` या नारंगी वर्ग के `offset` को `1s` में बदलकर देखें।

## फ़्लो और स्पेसिंग

| कंट्रोल | टाइमलाइन पर प्रभाव |
| --- | --- |
| `flow="parallel"` | चिल्ड्रन डिफ़ॉल्ट रूप से एक साथ चलते हैं। प्रत्येक की अपनी अवधि होती है। ऑटो-आकार वाला समूह सबसे लंबे इन-फ़्लो अंतराल के साथ अपनी पैडिंग लेता है। |
| `flow="sequence"` | चिल्ड्रन क्रम से चलते हैं। टॉप-लेवल एनिमेशन स्टेटमेंट भी क्रम से चलते हैं। |
| `gap` | अनुक्रम में आसन्न चिल्ड्रन के बीच समय जोड़ता है। |
| `padding`, `padding_start`, `padding_end` | किसी समूह की शुरुआत और अंत में समय आरक्षित करते हैं। `padding` दोनों छोर सेट करता है, और छोर-विशिष्ट एट्रिब्यूट इसे ओवरराइड कर सकते हैं। |
| `margin`, `margin_start`, `margin_end` | अपने पैरेंट के फ़्लो में किसी चाइल्ड के चारों ओर समय आरक्षित करते हैं। `margin` दोनों छोर सेट करता है। |
| `wait(500ms)` | चाइल्ड या टॉप-लेवल स्टेटमेंट के रूप में एक स्पष्ट विराम (pause) जोड़ता है। |

एक ही समानांतर (parallel) समूह के भीतर स्वतंत्र अनुक्रम बनाने के लिए दोनों फ़्लो को नेस्ट करें। डेमो में, नीले वर्ग की ऊपर और नीचे की गतियाँ एक अनुक्रम बनाती हैं जबकि उसका घूर्णन उसी के साथ समानांतर चलता है।

## निश्चित अवधि में कार्य को संरेखित करें

किसी समूह को समय विंडो देने के लिए उसकी `duration` सेट करें। पैडिंग, गैप और मार्जिन के बाद उस विंडो के भीतर बचे हुए अतिरिक्त समय को वितरित करने के लिए `justify` का उपयोग करें। नीचे दिए गए प्रत्येक वर्ग में समान ऊपर जाना, वापस लौटना और तीन-सेकंड की विंडो है।

```ebi-demo-open
type Alignment = "start" | "center" | "end" | "between" | "around" | "evenly"

fn compare(x: Percent, mode: Alignment): Animation {
    let tile = <Box w-22 h-22 rounded-5 bg-blue3 position={[x, 20%]}
        x_align={Align.Center} y_align={Align.Center} />
    return <Animation>
        <Text font_size={10pt} fill="light1" position={[x, 39%]}
            x_align={Align.Center} y_align={Align.Center}>{mode}</Text>
        {tile}
        <Animation flow="sequence" duration={3s} justify={mode}>
            {tile.shift([0%, -50%], duration=550ms, ease="smootherstep")}
            {tile.shift([0%, 50%], duration=550ms, ease="smootherstep")}
        </Animation>
    </Animation>
}

<Animation>
    {compare(-40%, "start")}
    {compare(-24%, "center")}
    {compare(-8%, "end")}
    {compare(8%, "between")}
    {compare(24%, "around")}
    {compare(40%, "evenly")}
</Animation>
```

- `start`, `center`, और `end` अनुक्रम को एक ब्लॉक के रूप में रखते हैं। समानांतर फ़्लो में, `center` और `end` प्रत्येक चाइल्ड को विंडो के सापेक्ष अलग-अलग संरेखित करते हैं।
- `between` सारा अतिरिक्त समय गतियों के बीच रखता है, इसलिए वह वर्ग सबसे अधिक समय शीर्ष पर बिताता है।
- `around` बाहरी किनारों को गतियों के बीच के स्थान की तुलना में आधा अतिरिक्त समय देता है। `evenly` प्रत्येक स्थान को बराबर हिस्सा देता है।

## समूह का आकार, ऑफ़सेट और क्लिपिंग

| कंट्रोल | टाइमलाइन पर प्रभाव |
| --- | --- |
| `duration="auto"` | डिफ़ॉल्ट मान। समूह के इन-फ़्लो चिल्ड्रन की अवधि मापता है। |
| `duration="match_parent"` | पैडिंग और चाइल्ड के मार्जिन के बाद सीमित पैरेंट की सामग्री अवधि का उपयोग करता है। पैरेंट को एक निश्चित अवधि या उसके अपने पैरेंट से प्राप्त अवधि दें। |
| `offset` | किसी चाइल्ड को उसके निर्धारित प्रारंभ समय से पहले या बाद में खिसकाता है। एक रिलेटिव चाइल्ड अनुक्रम में अपना मूल स्लॉट बनाए रखता है। |
| `position_mode="absolute"` | किसी चाइल्ड को पैरेंट की सामग्री शुरुआत, साथ ही उसके ऑफ़सेट और शुरुआती मार्जिन से रखता है। यह पैरेंट के फ़्लो में शून्य समय लेता है। |
| `overflow="hidden"` | डिफ़ॉल्ट मान। चाइल्ड क्रियाओं को समूह की विंडो तक क्लिप करता है। क्लिप की गई गति सीमा पर पहुँचे मान को बनाए रखती है। |
| `overflow="visible"` | किसी भी बाहरी समय सीमा के भीतर, चिल्ड्रन को समूह की विंडो से आगे चलते रहने देता है। |

नीला वर्ग ऊपर जाने और नीचे आने के लिए पूरी पैडेड विंडो लेता है। बैंगनी वर्ग का ऊपर उठना उसके अनुक्रम में `250ms` पहले शुरू होता है, और उसकी वापसी अपने मूल प्रारंभ समय पर ही होती है। नारंगी वर्ग अपने समूह के समाप्त होने पर आधे रास्ते में ही रुक जाता है। हरा वर्ग उसी गति को पूरा करता है क्योंकि उसका समूह ओवरफ़्लो की अनुमति देता है।

```ebi-demo-open
fn marker(x: Percent, color: Color): Element {
    return <Box w-30 h-30 rounded-6 fill={color} position={[x, 18%]}
        x_align={Align.Center} y_align={Align.Center} />
}

fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} fill="light1" position={[x, 39%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let blue = marker(-33%, Color("blue3"))
let purple = marker(-11%, Color("purple3"))
let orange = marker(11%, Color("orange2"))
let green = marker(33%, Color("green3"))
let rise = [0%, -46%]
let fall = [0%, 46%]

fn round_trip(item: Element, clipping: "hidden" | "visible"): Animation {
    return <Animation flow="sequence" duration={1.5s} overflow={clipping}>
        {item.shift(rise, duration=1s, ease="linear")}
        {item.shift(fall, duration=1s, ease="linear")}
    </Animation>
}

<Animation>
    {caption(-33%, "Fill time")}
    {caption(-11%, "Start early")}
    {caption(11%, "Clip")}
    {caption(33%, "Overflow")}
    {blue}{purple}{orange}{green}
</Animation>

<Animation duration={3s} padding={250ms}>
    <Animation duration="match_parent" target={blue}>
        <MoveTo to={Curve(points=[[-33%, 18%], [-33%, -28%], [-33%, 18%]])}
            duration="match_parent" ease="linear" />
    </Animation>
    <Animation flow="sequence" padding_start={250ms} gap={150ms}>
        <Animation offset={-250ms}>
            {purple.shift(rise, duration=750ms, ease="linear")}
        </Animation>
        {purple.shift(fall, duration=750ms, ease="linear")}
    </Animation>
    {round_trip(orange, "hidden")}
    {round_trip(green, "visible")}
</Animation>
```

## प्लान का पुन: उपयोग और दोहराव

किसी `Animation` को वेरिएबल में असाइन करें या फ़ंक्शन से लौटाएँ, फिर उसे जहाँ चलाना हो वहाँ रखें। डेमो का `bob` एक अनुक्रम लौटाता है। `bob(green, 350ms).repeat(4)` इसे अन्य ऑब्जेक्ट्स के साथ चार बार चलाता है। एक धनात्मक, परिमित चक्र के लिए जो लगातार चलता रहे, `.repeat(forever)` का उपयोग करें। एक निश्चित बाहरी विंडो अनिश्चित लूप को क्लिप कर सकती है। वर्तमान फ़्रेम को अनिश्चित काल तक रोके रखने के लिए `wait(forever)` का उपयोग करें।

## एनिमेशन मेथड

इन मेथड को किसी एलिमेंट या एलिमेंट की सूची पर कॉल करें। कोई भी क्रिया शुरू होने पर अपने लक्ष्य को दिखाती है। किसी विज़ुअल को पहले दिखाने के लिए उसका नाम या XML सीधे स्क्रिप्ट में या किसी `Animation` के चाइल्ड के रूप में रखें। आवश्यकतानुसार `duration` और `ease` सेट करें। डिफ़ॉल्ट अवधि `300ms` है। गति (motion) के लिए डिफ़ॉल्ट `"spring"` है, और फ़ेड, फ़िल तथा रिवील के लिए डिफ़ॉल्ट `"smootherstep"` है।

| मेथड | प्रभाव |
| --- | --- |
| `move_to([x, y])`, `shift([dx, dy])` | स्थिति सेट करें या ऑफ़सेट जोड़ें। लंबाई या प्रतिशत का उपयोग करें। |
| `rotate_to(angle)`, `scale_to(number)` | घुमाएँ या स्केल करें। `Box` अपने रिज़ॉल्व किए गए लेआउट आयत के केंद्र के चारों ओर घूमता है। |
| `fill_to(color)` | फ़िल रंग बदलें। |
| `fade_in()`, `fade_out()` | ओपैसिटी को एनिमेट करें। |
| `create()`, `uncreate()` | वेक्टर आउटलाइन बनाएँ या मिटाएँ। |
| `write()`, `unwrite()` | आउटलाइन को ट्रेस करके भरें या मिटाएँ। |
| `grow_from_center()`, `shrink_to_center()` | निश्चित-आकार वाले, केंद्रित और बिना घूमे एलिमेंट को स्केल करें। |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | किसी मूल बिंदु (origin) से क्षैतिज रूप से प्रकट या स्केल करें। |
| `ripple()` | किसी Box पर [प्रेस रिपल](elements/box.md#ripple-effects) चलाएँ। डिफ़ॉल्ट अवधि `825ms` है। |

किसी [म्यूटेबल वेरिएबल](variables.md) को बदलने के लिए `animate(input, to=value, duration=1s)` का उपयोग करें। [कीफ़्रेम](types/curves.md) के माध्यम से एनिमेट करने के लिए `curve=` पास करें।

## विज़ुअल जाँच

स्क्रीन से बाहर जाने वाले एलिमेंट को पकड़ने के लिए `assert(inside_canvas(card), at=1s)` का उपयोग करें। अन्य संबंधों में `above`, `below`, `left_of`, `right_of`, `contains`, `overlaps`, `disjoint`, और `touches` शामिल हैं। उदाहरण के लिए, `always(one.above(two))` पूरे एनिमेशन का परीक्षण करता है।
