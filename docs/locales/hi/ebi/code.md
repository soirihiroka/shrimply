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


इनलाइन कोड को लिटरल XML बॉडी या `lang="..."` के साथ `code={source}` के रूप में पास करें, अथवा `src="file.py"` से सीन के सापेक्ष कोई फ़ाइल लोड करें। निश्चित आयाम आपको [स्क्रॉल करने](layout.md#overflow-and-scrolling) या [लंबी पंक्तियों को रैप करने](layout/text.md#wrapping-and-whitespace) की सुविधा देते हैं; `TextCursor` विकल्पों के लिए [टेक्स्ट और फ़ॉन्ट](layout/text.md#text-editing-and-cursors) देखें।

शामिल भाषाएँ: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON, Bash, TOML, YAML, SQL और सादा टेक्स्ट।

## पैच और संपादन

```ebi-signature
code.edit(text?: String, font?: Font, animation: "morph" | "type" = "morph"): Animation
code.patch(patch?: String, src?: String, animation: "morph" | "type" = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: "morph" | "type" = "morph",
               file?: String): Animation
```

- पूरा ब्लॉक (`code.edit`) या चयनित रेंज (`selection.edit`) बदलें, अथवा यूनिफ़ाइड डिफ़ लागू करें (`code.patch`, डिस्क से पढ़ने के लिए `src="..."` और बहु-फ़ाइल डिफ़ के लिए `file="..."` पास करें)।
- `"type"` पहले अंतर तक बैकस्पेस करता है और नया टेक्स्ट टाइप करता है; `"morph"` बचे हुए टोकन को स्थानांतरित करता है और जोड़े या हटाए गए टेक्स्ट को क्रॉसफ़ेड करता है।
- `edit` की डिफ़ॉल्ट अवधि `0s` है; `patch` की डिफ़ॉल्ट अवधि `ease="spring"` के साथ `300ms` है।

## रेंज चुनें

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` के लिए एक अद्वितीय मिलान आवश्यक है (`occurrence` अस्पष्टता दूर करता है); `ranges` सभी मिलान लौटाता है। पंक्तियाँ, कॉलम, कैरेक्टर और आवृत्तियाँ 1 से शुरू होती हैं (`end_line` सम्मिलित है)। `patch` लागू करने के बाद रेंज फिर से क्वेरी करें।

| सिलेक्टर | मिलान |
| --- | --- |
| `name="WorkQueue.push"` | योग्य नाम या अद्वितीय सरल नाम से घोषणा। |
| `level=2` | सिंटैक्स ट्री की गहराई। |
| `line=24, end_line=28` | सम्मिलित पंक्ति अंतराल। |
| `line=24, column=8, length=5` | एक पंक्ति के भीतर का खंड। |
| `character=120, length=8` | ग्लोबल कैरेक्टर ऑफ़सेट और लंबाई। |
| `regex=r"return [0-9]+", occurrence=2` | रेगुलर एक्सप्रेशन मिलान। |
| `within=code.range(name="WorkQueue")` | किसी अन्य सिलेक्टर को बाहरी रेंज तक सीमित करता है। |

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

- `fold` और `unfold` की डिफ़ॉल्ट अवधि `100ms` है (`selection` को समाहित करने वाले सबसे भीतरी स्कोप को लक्षित करते हैं)।
- `CodeStyle` में `fill`, `background`, `opacity`, `bold`, `italic`, `underline` और `strike` सेट होते हैं; `CodeTheme` कैप्चर नियम, `selection` रंग, `selection_radius` और `inactive_opacity` कॉन्फ़िगर करता है; `CodeSpan` स्पष्ट रेंज को ओवरराइड करता है।
- `code.select()` हाइलाइट हटाता है; `code.style(spans=[])` स्पैन ओवरराइड हटाता है।
