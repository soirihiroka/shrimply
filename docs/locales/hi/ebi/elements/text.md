# टेक्स्ट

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

जैसे-जैसे रैपिंग नियम बदलते हैं, पैनल लगातार संकरा और चौड़ा होता रहता है। *First* के बाद
के स्पेस, *Second* से पहले के लाइन ब्रेक, और लंबे शब्द के टूटने के स्थान पर ध्यान दें।

ट्रिपल कोट्स लाइन ब्रेक और स्पेस को सुरक्षित रखते हैं। स्ट्रिंग के दोनों सिरों से व्हाइटस्पेस
हटाने के लिए `.trim()` कॉल करें। जब आप चाहते हैं कि कर्ली ब्रेसेस को सामान्य टेक्स्ट के रूप
में माना जाए, तो `r"""` का उपयोग करें।

## रैपिंग नियम चुनें

`Text` की शुरुआत `whitespace-normal` से होती है। टेक्स्ट या उसके पैरेंट `Box` पर कोई
यूटिलिटी लागू करें, या एनीमेशन के दौरान नियम बदलने के लिए `white_space={mode}` बाइंड करें।

| यूटिलिटी | स्पेस और टैब | स्पष्ट लाइन ब्रेक | बॉक्स के किनारे पर रैप होता है |
| --- | --- | --- | --- |
| `whitespace-normal` | समेटें (Collapse) | समेटें (Collapse) | हाँ |
| `whitespace-pre-wrap` | रखें (Keep) | रखें (Keep) | हाँ |
| `whitespace-pre-line` | समेटें (Collapse) | रखें (Keep) | हाँ |
| `whitespace-nowrap` | समेटें (Collapse) | समेटें (Collapse) | नहीं |
| `whitespace-pre` | रखें (Keep) | रखें (Keep) | नहीं |

किसी निश्चित चौड़ाई से बाहर निकलने वाले लंबे शब्द को तोड़ने के लिए `wrap-anywhere` या
`wrap-break-word` का उपयोग करें। ओवरफ़्लो को क्लिप करने के लिए `overflow-x-hidden` का
उपयोग करें। [कोड](../code.md) डिफ़ॉल्ट रूप से `whitespace-pre` का उपयोग करता है और लाइन
रैप होने पर भी सोर्स लाइन संख्याएँ बनाए रखता है।

## फ़ॉन्ट चुनें

फ़ॉन्ट फ़ैमिली और आकार चुनने के लिए `font_size={24pt}` और `font={Font(["sans-serif"])}`
सेट करें।

अधिक मोटे टेक्स्ट के लिए `font_weight={650}` सेट करें। वेट 1 से 1000 तक होता है और
डिफ़ॉल्ट रूप से 400 होता है। वेरिएबल फ़ॉन्ट अपने नामित स्टाइल्स के बीच के वेट का भी उपयोग
कर सकते हैं।
