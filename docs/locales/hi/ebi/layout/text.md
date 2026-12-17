# टेक्स्ट

`Text` स्टाइल की गई बहु-पंक्ति टाइपोग्राफ़ी रेंडर करता है जो [Box लेआउट](../layout.md) में भाग लेती है और एनिमेटेड सामग्री संपादन, फ़ॉन्ट बदलाव तथा दृश्यमान कर्सर का समर्थन करती है।

```ebi-demo-open
let sample = """
First   line.
Second line with several words.
AnExtraordinarilyLongWord
""".trim()

mut mode: "normal" | "pre-wrap" | "nowrap" | "pre-line" = "normal"
mut breaking: "normal" | "anywhere" = "normal"
mut panel_width = 300pt
let heading = <Text font_size={20pt} fill="blue2" position={[0pt,-90pt]}>{mode} · {breaking}</Text>
let panel = <Box width={panel_width} height={145pt} p-16 rounded-lg bg-card_bg_dark
    white_space={mode} overflow_wrap={breaking} overflow-x-hidden
    x_align={Align.Center} y_align={Align.Center}>
    <Text font_size={18pt} text={sample} />
</Box>
panel
heading

let resize = <Animation flow="sequence">
    {animate(panel_width, to=185pt, duration=1.4s, ease="smootherstep")}
    {animate(panel_width, to=300pt, duration=1.4s, ease="smootherstep")}
</Animation>

<Animation>
    {resize.repeat(3)}
    <Animation flow="sequence">
        {wait(800ms)}
        {animate(mode, to="pre-wrap", duration=0s)}
        {wait(1.6s)}
        {animate(breaking, to="anywhere", duration=0s)}
        {wait(1.2s)}
        {animate(mode, to="nowrap", duration=0s)}
        {wait(1.3s)}
        {animate(mode, to="pre-line", duration=0s)}
        {wait(1.5s)}
        {animate(mode, to="normal", duration=0s)}
        {animate(breaking, to="normal", duration=0s)}
    </Animation>
</Animation>
```


## रैपिंग और व्हाइटस्पेस

`Text` डिफ़ॉल्ट रूप से `whitespace-normal` उपयोग करता है (जबकि [कोड](../code.md) डिफ़ॉल्ट रूप से `whitespace-pre` उपयोग करता है)। सीधे `Text` पर यूटिलिटी लागू करें, घेरे हुए `Box` से इनहेरिट करें, या गतिशील रूप से बदलने के लिए `white_space={mode}` बाइंड करें:

| यूटिलिटी | स्पेस और टैब | स्पष्ट लाइन ब्रेक | बॉक्स के किनारे पर रैप होता है |
| --- | --- | --- | --- |
| `whitespace-normal` | समेटें | समेटें | हाँ |
| `whitespace-pre-wrap` | रखें | रखें | हाँ |
| `whitespace-pre-line` | समेटें | रखें | हाँ |
| `whitespace-nowrap` | समेटें | समेटें | नहीं |
| `whitespace-pre` | रखें | रखें | नहीं |

निश्चित चौड़ाई से अधिक लंबे टोकन तोड़ने के लिए `wrap-anywhere` या `wrap-break-word` (`overflow_wrap`) जोड़ें, और क्षैतिज ओवरफ़्लो क्लिप करने के लिए `overflow-x-hidden` जोड़ें।

## फ़ॉन्ट और वेट

- `Font(["Bricolage Grotesque", "sans-serif"])` इंस्टॉल किए गए, बंडल किए गए या रिमोट Google Fonts अथवा किसी सापेक्ष फ़ॉन्ट फ़ाइल पथ का क्रमबद्ध फ़ॉलबैक स्टैक निर्दिष्ट करता है। `Text` का डिफ़ॉल्ट `Font(["sans-serif"])` है; [कोड](../code.md) का डिफ़ॉल्ट `Font(["monospace"])` है।
- `font_size={24pt}` (या `text-sm`, `text-base`, `text-lg`, `text-xl`, `title`) और `font_weight={650}` (`1` से `1000`, डिफ़ॉल्ट `400`; वेरिएबल फ़ॉन्ट मध्यवर्ती वेट को सहजता से इंटरपोलेट करते हैं) सेट करें।
- `fill="light1"`, `text-blue2` या एक [लीनियर ग्रेडिएंट](../graphics.md#linear-gradients) सेट करें।

## टेक्स्ट संपादन और कर्सर

टाइमलाइन पर किसी `Text` एलिमेंट की स्ट्रिंग या `Font` को बदलने के लिए `.edit(...)` का उपयोग करें, और एक या अधिक 1-आधारित `(row, column)` कर्सर दिखाने के लिए `TextCursor` मान जोड़ें:

```ebi-demo-open
let line = <Text font_size={28pt} font_weight={650} fill="light1"
    x_align={Align.Center} y_align={Align.Center}>Draft cut</Text>
line
wait(450ms)
line.edit("Draft timeline", animation="type", duration=650ms)
wait(450ms)
line.edit("Final timeline", animation="morph", duration=650ms)
wait(500ms)
```

```ebi-signature
text.edit(
    text?: String,
    font?: Font,
    animation: "morph" | "type" = "morph",
    duration: Duration = 0s,
    ease: Easing = "spring"
): Animation

TextCursor(
    row: Number,
    column: Number,
    shape: "bar" | "block" = "bar",
    color?: Color,
    width?: Length,
    radius?: Length
): TextCursor
```

- `"type"` साझा उपसर्ग को सुरक्षित रखता है, पहले अंतर तक बैकस्पेस करता है और नए अक्षर टाइप करता है।
- `"morph"` बने रहने वाले अक्षरों को उनके नए स्थानों पर ले जाता है जबकि जोड़े और हटाए गए अक्षरों को फ़ेड करता है।
- स्थान पर फ़ॉन्ट बदलने के लिए `text` के बिना `line.edit(font=new_font)` कॉल करें (या जब टेक्स्ट स्वयं किसी सिग्नल से संचालित हो तो `font={sig_font}` बाइंड करें)।
- `Text` या [कोड](../code.md) पर `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]` पास करें (`"bar"` सम्मिलन बिंदु दर्शाता है; `"block"` अक्षर सेल को ढकता है)।
