# आकार और आइकन

रेखाएँ, चाप (आर्क), वृत्त और बंद आकृतियाँ बनाने के लिए `Path` का उपयोग करें। प्रत्येक सेगमेंट
पिछले अंतिम बिंदु से शुरू होता है। एक रेखा `to` के साथ अपना अंतिम बिंदु बताती है। एक चाप
अपना `center` और `sweep` बताता है। वर्तमान बिंदु से केंद्र की दूरी त्रिज्या तय करती है।
धनात्मक कोण दक्षिणावर्त (क्लॉकवाइज़) घूमते हैं, ऋणात्मक कोण वामावर्त (काउंटरक्लॉकवाइज़)
घूमते हैं, और 360 डिग्री एक पूरा वृत्त बनाता है।

```ebi-demo-open
Path(start = [-52pt, -24pt], segments = [
    {to = [0pt, -24pt]},
    {center = [0pt, 0pt], sweep = 90deg},
    {to = [24pt, 32pt]},
], width = 6pt, cap = "round", fill = Color("blue2"))

Path(position = [95pt, 0pt], start = [24pt, 0pt],
    segments = [{center = [0pt, 0pt], sweep = 360deg}],
    closed = true, fill = Color("purple3"))
```

खुला पाथ डिफ़ॉल्ट रूप से 1pt स्ट्रोक का उपयोग करता है। इसे बदलने के लिए `width` सेट करें।
बंद पाथ अपने पहले और अंतिम बिंदु को जोड़ता है और जब तक आप स्ट्रोक की चौड़ाई सेट नहीं करते,
घिरे हुए क्षेत्र को भरता है। `cap` के लिए `"butt"` (डिफ़ॉल्ट), `"round"`, या `"square"`
स्वीकार्य हैं। `join` के लिए `"round"` (डिफ़ॉल्ट), `"bevel"`, या `"miter"` स्वीकार्य हैं।

फ़िल के लिए [रंग और ग्रेडिएंट](../types/colors.md) और पाथ को हिलाने या प्रकट करने के लिए
[एनीमेशन मेथड्स](../animation.md#animation-methods) का उपयोग करें। ऐसे आयताकार एलिमेंट्स
के लिए जिन्हें लेआउट या गोलाकार कोनों की भी आवश्यकता है, `Box` का उपयोग करें।

## आइकन

बंडल किए गए आइकन सेट से आइकन बनाने के लिए `Icon` का उपयोग करें। आर्टवर्क और उसके स्ट्रोक्स
को रंगने के लिए `fill` या ग्रेडिएंट यूटिलिटीज़ का उपयोग करें। आइकन वेक्टर पाथ होते हैं और
सीन के साथ स्केल होते हैं।

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | आर्टवर्क | `variant` |
| --- | --- | --- |
| `adw` (डिफ़ॉल्ट) | Adwaita और GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular` (डिफ़ॉल्ट), `filled`, `light` |
| `material` | Google Material Symbols | `outlined` (डिफ़ॉल्ट), `rounded`, `sharp`, `outlined-filled`, `rounded-filled`, `sharp-filled` |

Adwaita नाम वैकल्पिक `-symbolic` प्रत्यय स्वीकार करते हैं। Fluent और Material में `mail`,
`arrow_left`, और `calendar_month` जैसे नाम उपयोग होते हैं। उपलब्धता आइकन और वेरिएंट के
अनुसार अलग-अलग होती है। यह API पाथ-आधारित आर्टवर्क को सपोर्ट करता है, और उन आइकन के लिए
त्रुटि रिपोर्ट करता है जिन्हें एम्बेडेड इमेज या SVG इफेक्ट्स की आवश्यकता होती है।

आइकन डिफ़ॉल्ट रूप से अपने सोर्स आकार में होता है। इसे आनुपातिक रूप से आकार देने के लिए
`width` या `height` सेट करें। यदि दोनों सेट किए गए हों, तो आर्टवर्क फ़्रेम के भीतर केंद्रित
होता है और अपना आस्पेक्ट रेशियो बनाए रखता है। आइकन सामान्य एलिमेंट लेआउट और एनीमेशन
प्रॉपर्टीज़ स्वीकार करते हैं, जिनमें ओपैसिटी, रोटेशन और स्केल शामिल हैं। आप
`Icon("search", set = "material", width = 24pt, fill = Color("blue2"))` भी कॉल कर सकते हैं।
