# कोड

```ebi-demo-open
type PreviewEdit = "type" | "morph"
let effect: PreviewEdit = "type"
let pattern = r"0[0-9]"
let replacement = "04"
mut row = 1
mut column = 1
mut cursor_shape: "block" | "bar" = "block"
sig cursors: List<TextCursor> = [TextCursor(row, column, shape=cursor_shape)]
fn highlight(radius: Length): CodeTheme {
    return CodeTheme(selection=Color("#3584e470"), inactive_opacity=0.65, selection_radius=radius)
}

let view = <Code lang="python" width={84%} h-134 font_size={13pt} line_height={18pt}
    theme={highlight(0pt)} cursors={cursors} line_numbers={true} scope_indicators={true}
    position={[0pt, -14pt]} x_align={Align.Center} y_align={Align.Center}>
    def summarize(items):
        total = sum(items)
        return f"{total:02}"

    def report(items):
        label = summarize(items)
        return f"Total: {label}"
</Code>
let command_hint = <Text font={Font(["monospace"])} font_size={14pt} fill="blue2"
    position={[0pt, 81pt]} x_align={Align.Center} y_align={Align.Center}>NORMAL</Text>
view
command_hint
wait(450ms)
command_hint.edit("3Gf0v")
row = 3
column = 21
view.range(regex="0", within=view.range(name="summarize")).select(duration=250ms, ease="smooth")
wait(350ms)
command_hint.edit("l")
column = 22
view.range(regex=pattern).select(duration=250ms, ease="smooth")
view.style(theme=highlight(2pt), duration=500ms, ease="smooth")
wait(400ms)
command_hint.edit("<Esc>")
view.select(duration=200ms)
command_hint.edit(":%s/" + pattern + "/" + replacement + "/")
view.range(regex=pattern).select(duration=250ms, ease="smooth")
wait(650ms)
cursor_shape = "bar"
view.range(regex=pattern).edit(code=replacement, duration=750ms, animation=effect)
wait(400ms)
cursor_shape = "block"
command_hint.edit("ggzc")
row = 1
column = 1
view.range(name="summarize").fold(duration=150ms, ease="smooth")
wait(650ms)
command_hint.edit("zo")
view.range(name="summarize").unfold(duration=150ms, ease="smooth")
wait(900ms)
```

यह प्रीव्यू एक Vim संपादन क्रम का अनुसरण करता है। `v` कैरेक्टर-आधारित चयन शुरू करता है, `l` इसे बढ़ाता है, `:%s` रेगेक्स मिलान को प्रतिस्थापित करता है, और `zc` तथा `zo` `summarize` फ़ोल्ड को बंद और खोलते हैं। स्रोत में `replacement` बदलें या `effect = "morph"` आज़माएँ।

इनलाइन स्रोत को एक `lang` दें और इसे `code={source}` के रूप में या लिटरल XML बॉडी के रूप में पास करें। सीन स्रोत के सापेक्ष किसी फ़ाइल को लोड करने के लिए `src="file.py"` का उपयोग करें। निश्चित आयाम आपको [स्क्रॉल करने](elements/box.md#scrolling) या [लंबी पंक्तियों को रैप करने](elements/text.md) की सुविधा देते हैं।

`Code` डिफ़ॉल्ट रूप से मोनोस्पेस फ़ॉन्ट उपयोग करता है। `Text` डिफ़ॉल्ट रूप से सैंस-सेरिफ़ उपयोग करता है।

दोनों कर्सर की सूची स्वीकार करते हैं। पंक्तियाँ और कॉलम 1 से शुरू होते हैं। `"bar"` कर्सर सम्मिलन बिंदु (insertion point) को चिह्नित करता है। `"block"` कर्सर डिफ़ॉल्ट रूप से अगले अक्षर को ढकता है। किसी भी आकार को कस्टमाइज़ करने के लिए `color`, `width`, या `radius` सेट करें।

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## पैच और संपादन

`CodeStyle`, `CodeTheme` और `CodeSpan` उन्हीं नामों वाले कंस्ट्रक्टर द्वारा लौटाए गए रिकॉर्ड के नाम हैं। `Text.edit` और `Code.edit` की डिफ़ॉल्ट अवधि `0s` है। फ़ोल्ड और अनफ़ोल्ड करने की डिफ़ॉल्ट अवधि `100ms` है। अन्य समयबद्ध मेथड की डिफ़ॉल्ट अवधि `300ms` है। किसी समयबद्ध संपादन की गति बदलने के लिए `ease` सेट करें। इसका डिफ़ॉल्ट मान `"spring"` है।

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

टाइमलाइन पर किसी `Text` या `Code` की सामग्री को बदलने के लिए `edit(text, font=...)` का उपयोग करें। वर्तमान टेक्स्ट को बनाए रखते हुए फ़ॉन्ट बदलने के लिए `edit(font=...)` का उपयोग करें। सिग्नल द्वारा संचालित टेक्स्ट के लिए, समय के साथ फ़ॉन्ट बदलने हेतु फ़ॉन्ट को एक सिग्नल से बाइंड करें। `Code` प्रतिस्थापन को अपनी वर्तमान भाषा में हाइलाइट करता है। किसी स्रोत रेंज को बदलने के लिए `selection.edit(code=...)` का उपयोग करें, या `code.patch(patch=...)` को एक यूनिफ़ाइड डिफ़ स्ट्रिंग पास करें। दोनों में से कोई भी मेथड इनलाइन सामग्री के स्थान पर `src=...` के माध्यम से प्रतिस्थापन या पैच फ़ाइल स्वीकार करता है। जब डिफ़ में कई फ़ाइलों के बदलाव हों, तो `file` निर्दिष्ट करें।

* `type` बदली गई श्रृंखला के साझा उपसर्ग (shared prefix) को बनाए रखता है, पहले अंतर तक बैकस्पेस करता है, और फिर प्रतिस्थापन टाइप करता है।
* `morph` शेष रहने वाले टेक्स्ट को स्थानांतरित करता है और प्रवेश करने या हटने वाले अक्षरों को फ़ेड करता है।

`EditAnimation`, `"type" | "morph"` है। समयबद्ध मेथड `"linear"` या `"smooth"` जैसा एक `Easing` लेते हैं।

## रेंज चुनें

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` को एक सिलेक्टर और एक अद्वितीय मिलान (unique match) की आवश्यकता होती है। `ranges` सभी मिलान लौटाता है, जो खाली भी हो सकते हैं; `occurrence` केवल `range` पर उपलब्ध है।

| सिलेक्टर | अर्थ |
| --- | --- |
| `name="WorkQueue.push"` | क्वालिफ़ाइड घोषणा नाम; एक अद्वितीय सरल नाम भी काम करता है। |
| `level=2` | सिंटैक्स गहराई (depth)। |
| `line=24, end_line=28` | स्रोत पंक्ति अंतराल। |
| `line=24, column=8, length=5` | किसी स्रोत पंक्ति के भीतर का टेक्स्ट। |
| `character=120, length=8` | ग्लोबल कैरेक्टर ऑफ़सेट पर स्थित टेक्स्ट। |
| `regex="return [0-9]+", occurrence=2` | एक रेगेक्स मिलान; रेगेक्स मँझले कोष्ठकों के लिए रॉ स्ट्रिंग का उपयोग करें। |
| `within=code.range(name="WorkQueue")` | किसी अन्य सिलेक्टर को इस अंतराल तक सीमित करें। |

पंक्तियाँ, कॉलम, अक्षर और घटनाएँ (occurrences) 1 से शुरू होते हैं। `end_line` सिलेक्टर उस पंक्ति को शामिल करता है; लौटाए गए `CodeRange` के अंतिम बिंदु अपवर्जी (exclusive) होते हैं। बाउंड रेंज एक ही व्यू/संस्करण से संबंधित होती हैं। पैच के बाद फिर से क्वेरी करें; इनलाइन चेन अपने एनिमेशन के रखे जाने पर रिज़ॉल्व होती हैं।

## फ़ोल्ड और स्टाइल

```ebi-demo-open
let alternate: "fade" | "morph" = "fade"
let view = <Code lang="python" width={86%} h-114 font_size={12pt}
    line_numbers={true} scope_indicators={true}
    x_align={Align.Center} y_align={Align.Center}>
    def total(x, y):
        result = x + y
        return result

    print(total(2, 3))
</Code>
let scope = view.range(name="total")
view
wait(500ms)
scope.fold(duration=300ms, ease="linear")
wait(400ms)
scope.unfold(duration=300ms, ease="linear")
wait(500ms)
scope.fold(animation=alternate, duration=300ms, ease="linear")
wait(400ms)
scope.unfold(animation=alternate, duration=300ms, ease="linear")
wait(500ms)
```

पहला फ़ोल्ड और अनफ़ोल्ड डिफ़ॉल्ट रूप से `"collapse"` और `"expand"` का उपयोग करता है। जैसे-जैसे नीचे की पंक्तियाँ खिसकती हैं, बॉडी की दृश्य ऊँचाई बदलती है। दूसरी जोड़ी लेआउट को क्रॉसफ़ेड करने के लिए `"fade"` का उपयोग करती है। शेष रहने वाले टेक्स्ट को खिसकाने और बदले हुए हिस्सों को फ़ेड करने के लिए `alternate = "morph"` आज़माएँ।

```ebi-signature
selection.fold(animation: "collapse" | "morph" | "fade" = "collapse"): Animation
selection.unfold(animation: "expand" | "morph" | "fade" = "expand"): Animation
selection.select(): Animation
selection.scroll_to(align: "nearest" | "start" | "center" | "end" = "nearest"): Animation
selection.style(style: CodeStyle): Animation
code.select(ranges?: List<CodeRange>): Animation
code.style(spans?: List<CodeSpan>, theme?: CodeTheme,
           line_numbers?: Bool, scope_indicators?: Bool): Animation
```

फ़ोल्ड एक स्कोप को स्वतंत्र रूप से प्रभावित करते हैं। पंक्ति या रेगेक्स चयन अपने सबसे भीतरी समाहित स्कोप को चुनता है। यही एनिमेशन विकल्प `code.fold(range=selection)` और `code.unfold(range=selection)` के साथ भी काम करते हैं।

`CodeStyle` fill, background, opacity, bold, italic, underline और strike स्वीकार करता है; `CodeTheme` नामित कैप्चर नियम लागू करता है, और `CodeSpan` स्पष्ट स्रोत रेंज को ओवरराइड करता है। बाद वाले स्पैन प्रभावी होते हैं। `code.select()` चयन को साफ़ करता है; `code.style(spans=[])` स्पैन ओवरराइड को साफ़ करता है।

हाइलाइट रंग और अल्फ़ा को नियंत्रित करने के लिए `CodeTheme` पर `selection` सेट करें, और इसके कोने की त्रिज्या नियंत्रित करने के लिए `selection_radius` सेट करें। जब कोई रेंज चयनित हो, तो इनमें से किसी भी बदलाव को एनिमेट करने के लिए `code.style(theme=..., duration=...)` का उपयोग करें। आसपास के कोड को पूर्ण ओपैसिटी पर रखने के लिए `inactive_opacity=1` सेट करें।

पंक्ति संख्याएँ और स्कोप संकेतक डिफ़ॉल्ट रूप से छिपे होते हैं। इन्हें `code.style(line_numbers=true, scope_indicators=true)` से एनिमेट करें। स्कोप शेवरॉन फ़ोल्ड करने के साथ घूमते हैं। सिग्नल के स्वामित्व वाली प्रॉपर्टी को दूसरे स्टाइल/पैच राइटर के बजाय उसके इनपुट के माध्यम से बदला जाना चाहिए।

बंडल्ड भाषाएँ: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON, Bash, TOML, YAML, SQL और सादा टेक्स्ट। अमान्य प्रदर्शित कोड सिंटैक्स डायग्नोस्टिक्स के साथ दृश्यमान रहता है।
