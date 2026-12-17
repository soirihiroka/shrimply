# आकार और आइकन

## वेक्टर पाथ

पॉलीलाइन, वृत्ताकार चाप और बंद वेक्टर आकार खींचने के लिए `Path` का उपयोग करें। प्रत्येक खंड वहीं से शुरू होता है जहाँ पिछला खंड समाप्त हुआ था: `{to = [x, y]}` एक सीधी रेखा खींचता है, और `{center = [cx, cy], sweep = angle}` `center` के चारों ओर एक चाप घुमाता है (धनात्मक कोण दक्षिणावर्त घूमते हैं; `360deg` एक पूर्ण वृत्त बनाता है)।

```ebi-demo-open
mut head = 0.25

Path(start=[-110pt, -24pt], segments=[
    {to=[-58pt, -24pt]},
    {center=[-58pt, 0pt], sweep=90deg},
    {to=[-34pt, 32pt]},
], width=6pt, cap="round", fill=Color("blue2"))

Path(position=[18pt, 0pt], start=[26pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, fill=Color("purple3"))

Path(position=[102pt, 0pt], start=[28pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, width=5pt, cap="round", progress=head, span=0.35, fill=Color("orange3"))

animate(head, to=1, duration=1.8s, ease="linear")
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
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | कैटलॉग | `variant` |
| --- | --- | --- |
| `"adw"` (डिफ़ॉल्ट) | Adwaita और GNOME Icon Development Kit | `"symbolic"` (`name` पर वैकल्पिक `-symbolic` प्रत्यय) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (डिफ़ॉल्ट), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (डिफ़ॉल्ट), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

आनुपातिक रूप से स्केल करने के लिए एक आयाम (`width` या `height`) सेट करें, या आस्पेक्ट रेशियो बनाए रखते हुए आइकन को उस बॉक्स के केंद्र में रखने के लिए दोनों सेट करें। आप `Icon("search", set="material", width=24pt, fill=Color("blue2"))` भी कॉल कर सकते हैं।
