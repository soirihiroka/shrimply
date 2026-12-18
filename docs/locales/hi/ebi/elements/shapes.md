# आकार और आइकन

## वेक्टर पाथ

पॉलीलाइन, वृत्ताकार चाप और बंद वेक्टर आकार खींचने के लिए `Path` का उपयोग करें। प्रत्येक खंड वहीं से शुरू होता है जहाँ पिछला खंड समाप्त हुआ था: `{to = [x, y]}` एक सीधी रेखा खींचता है, और `{center = [cx, cy], sweep = angle}` `center` के चारों ओर एक चाप घुमाता है (धनात्मक कोण दक्षिणावर्त घूमते हैं; `360deg` एक पूर्ण वृत्त बनाता है)।

```ebi-demo-open
mut turn = 0.25

let ribbon = Path(
    position = [-145pt, 0pt],
    start = [-38pt, 34pt],
    segments = [
        { to = [-38pt, -12pt] },
        { center = [-19pt, -12pt], sweep = 180deg },
        { to = [0pt, 12pt] },
        { center = [19pt, 12pt], sweep = -180deg },
        { to = [38pt, -34pt] },
    ],
    width = 6pt,
    cap = "round",
    fill = LinearGradient(
        angle = 35deg,
        stops = [{ offset = 0, color = Color("blue2") }, { offset = 1, color = Color("green2") }]
    )
)

let arch = Path(
    position = [0pt, 0pt],
    start = [-32pt, 34pt],
    segments = [
        { to = [-32pt, -2pt] },
        { center = [0pt, -2pt], sweep = 180deg },
        { to = [32pt, 34pt] },
    ],
    closed = true,
    fill = LinearGradient(
        angle = 135deg,
        stops = [{ offset = 0, color = Color("purple2") }, { offset = 1, color = Color("purple4") }]
    )
)

let track = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }],
    closed = true,
    width = 6pt,
    fill = Color("dark2")
)
let sweep = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }, { center = [0pt, 0pt], sweep = 120deg }],
    width = 6pt,
    cap = "round",
    progress = turn,
    span = 0.25,
    fill = Color("orange3")
)

arch
track
sweep
<Animation>
    <Animation flow="sequence">
        {ribbon.create(duration = 1s)}
        {wait(400ms)}
        {ribbon.uncreate(duration = 1s)}
    </Animation>
    <Animation flow="sequence">
        {arch.scale_to(1.12, duration = 1.2s, ease = "smootherstep")}
        {arch.scale_to(1, duration = 1.2s, ease = "smootherstep")}
    </Animation>
    {animate(turn, to = 1, duration = 2.4s, ease = "linear")}
</Animation>
```

- खुले पाथ डिफ़ॉल्ट रूप से `1pt` स्ट्रोक (`width=1pt`) का उपयोग करते हैं। बंद पाथ (`closed=true`) अंतिम बिंदु को वापस `start` से जोड़ते हैं और उनके अंदरूनी हिस्से को भरते हैं, जब तक कि आप स्पष्ट स्ट्रोक `width` सेट न करें।
- `cap` में `"butt"` (डिफ़ॉल्ट), `"round"` या `"square"` स्वीकार किया जाता है; `join` में `"round"` (डिफ़ॉल्ट), `"bevel"` या `"miter"` स्वीकार किया जाता है।
- किसी भी स्ट्रोक किए गए `Path` पर, `progress` (`0..1`, डिफ़ॉल्ट `1`) पाथ की लंबाई के अंश के रूप में अग्रणी सिरे की स्थिति तय करता है और `span` (`0..1`, डिफ़ॉल्ट `1`) उसके पीछे दिखाई देने वाली ट्रेल को सीमित करता है।
- पाथ को [रंगों या लीनियर ग्रेडिएंट](../graphics.md) से स्टाइल करें और `create()`, `write()` तथा `transform_to(...)` जैसी [एनिमेशन विधियों](../animation.md#animation-methods) से एनिमेट करें। 2D मैपिंग फ़ंक्शन द्वारा कोऑर्डिनेट ग्रिड और पॉलीलाइन को विकृत करने के लिए, [विकृत होने योग्य ग्रिड और पाथ](../charts/functions-and-data.md#deformable-grids-and-paths) देखें।

## गति ट्रेल

`TracedPath(marker, window=850ms)` `marker.position` के अंतिम `window` समय (डिफ़ॉल्ट `1s`) का अनुसरण करते हुए एक सीकेबल ट्रेल खींचता है। `marker` को ऊपर दिखाने के लिए इसे ट्रेस के बाद माउंट करें:

```ebi-scene
../scenes/traced_path.ebi
```

- मार्कर को केंद्रित करें (`x_align={Align.Center}`, `y_align={Align.Center}`), `position` के लिए पॉइंट कोऑर्डिनेट का उपयोग करें, और दोनों एलिमेंट्स को शीर्ष स्तर पर या एक निश्चित आकार के `Box` के भीतर मार्कर पर `absolute` के साथ रखें (दोनों को लाइव `sig` सूचियों से बाहर रखें)।
- अधिक तीखे मोड़ों के लिए `samples` (डिफ़ॉल्ट `64`) बढ़ाएँ, और `width`, `fill`, `opacity`, `cap` तथा `join` से स्ट्रोक को स्टाइल करें।

## आइकन

Ebi के बंडल किए गए आइकन कैटलॉग से स्केलेबल वेक्टर आर्टवर्क रेंडर करने के लिए `Icon` का उपयोग करें, जिन्हें `fill` या [ग्रेडिएंट यूटिलिटीज़](../graphics.md#linear-gradients) से रंगा जा सकता है:

```ebi-demo-open
mut folder_size = 56pt

let folder = <Icon
    name="document-open-symbolic"
    set="adw"
    width={folder_size}
    fill="blue2"
    position={[-135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let mail = <Icon
    name="mail"
    set="fluent"
    variant="filled"
    w-56
    fill="light1"
    position={[0pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let star = <Icon
    name="star"
    set="material"
    variant="rounded"
    w-60
    bg-linear-to-br
    from-yellow1
    to-orange3
    position={[135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>

folder
mail
star

<Animation>
    <Animation flow="sequence">
        <Animation>
            {folder.shift([0pt, -28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(-14deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 84pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
        {wait(200ms)}
        <Animation>
            {folder.shift([0pt, 28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(0deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 56pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
    </Animation>
    <Animation flow="sequence" padding_start={250ms}>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 450ms, ease = "smootherstep")}
            {mail.scale_to(0.85, duration = 450ms, ease = "smootherstep")}
        </Animation>
        <Animation>
            {mail.shift([0pt, -48pt], duration = 650ms, ease = "spring")}
            {mail.scale_to(1.32, duration = 650ms, ease = "spring")}
            {mail.fill_to(Color("green2"), duration = 650ms)}
        </Animation>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 550ms, ease = "smootherstep")}
            {mail.scale_to(1, duration = 550ms, ease = "smootherstep")}
            {mail.fill_to(Color("light1"), duration = 550ms)}
        </Animation>
    </Animation>
    <Animation padding_start={450ms}>
        <Animation flow="sequence">
            <Animation>
                {star.shift([0pt, -26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1.4, duration = 750ms, ease = "smootherstep")}
            </Animation>
            <Animation>
                {star.shift([0pt, 26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1, duration = 750ms, ease = "smootherstep")}
            </Animation>
        </Animation>
        {star.rotate_to(360deg, duration = 1.5s, ease = "smootherstep")}
    </Animation>
</Animation>
```

| `set` | कैटलॉग | `variant` |
| --- | --- | --- |
| `"adw"` (डिफ़ॉल्ट) | Adwaita और GNOME Icon Development Kit | `"symbolic"` (`name` पर वैकल्पिक `-symbolic` प्रत्यय) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (डिफ़ॉल्ट), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (डिफ़ॉल्ट), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

आनुपातिक रूप से स्केल करने के लिए एक आयाम (`width` या `height`) सेट करें, या आस्पेक्ट रेशियो बनाए रखते हुए आइकन को उस बॉक्स के केंद्र में रखने के लिए दोनों सेट करें। आप `Icon("search", set="material", width=24pt, fill=Color("blue2"))` भी कॉल कर सकते हैं।
