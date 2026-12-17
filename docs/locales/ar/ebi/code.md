# الشيفرة البرمجية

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


مرّر الشيفرة المضمّنة كمحتوى XML حرفي أو عبر `code={source}` مع `lang="..."`، أو حمّل ملفًا نسبيًا إلى المشهد عبر `src="file.py"`. تتيح لك الأبعاد الثابتة [التمرير](layout.md#overflow-and-scrolling) أو [التفاف الأسطر الطويلة](layout/text.md#wrapping-and-whitespace)؛ وراجع [النص والخطوط](layout/text.md#text-editing-and-cursors) لخيارات `TextCursor`.

اللغات المضمّنة: Ebi وPython وRust وJavaScript وTypeScript وTSX وC/C++ وJSON وBash وTOML وYAML وSQL والنص العادي.

## الترقيع والتحرير

```ebi-signature
code.edit(text?: String, font?: Font, animation: "morph" | "type" = "morph"): Animation
code.patch(patch?: String, src?: String, animation: "morph" | "type" = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: "morph" | "type" = "morph",
               file?: String): Animation
```

- استبدل الكتلة بأكملها (`code.edit`) أو نطاقًا محددًا (`selection.edit`) أو طبّق فرقًا موحدًا (`code.patch` مع تمرير `src="..."` للقراءة من القرص و`file="..."` لفروق متعددة الملفات).
- يمسح `"type"` للخلف حتى أول اختلاف ثم يكتب البديل؛ بينما يحرّك `"morph"` الرموز الباقية ويجري انتقالًا متلاشيًا للنص المضاف أو المحذوف.
- المدة الافتراضية لـ `edit` هي `0s`، والمدة الافتراضية لـ `patch` هي `300ms` مع `ease="spring"`.

## تحديد نطاق

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

يتطلب `range` مطابقة فريدة (يزيل `occurrence` اللبس)، بينما يُرجع `ranges` جميع المطابقات. تبدأ الأسطر والأعمدة والمحارف ومرات الظهور من 1 (`end_line` شامل). أعد الاستعلام عن النطاقات بعد تطبيق `patch`.

| المحدّد | المطابقات |
| --- | --- |
| `name="WorkQueue.push"` | تصريح بالاسم المؤهل أو باسم بسيط فريد. |
| `level=2` | عمق شجرة البنية النحوية. |
| `line=24, end_line=28` | مجال أسطر شامل للطرفين. |
| `line=24, column=8, length=5` | مقطع داخل سطر. |
| `character=120, length=8` | إزاحة المحارف العامة والطول. |
| `regex=r"return [0-9]+", occurrence=2` | مطابقة تعبير نمطي. |
| `within=code.range(name="WorkQueue")` | يقيّد محدّدًا آخر ضمن نطاق خارجي. |

## الطيّ والتنسيق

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

- المدة الافتراضية لـ `fold` و`unfold` هي `100ms` (تستهدف النطاق الداخلي الأقرب الذي يحتوي على `selection`).
- يضبط `CodeStyle` الخصائص `fill` و`background` و`opacity` و`bold` و`italic` و`underline` و`strike`؛ ويضبط `CodeTheme` قواعد الالتقاط ولون `selection` و`selection_radius` و`inactive_opacity`؛ ويتجاوز `CodeSpan` نطاقات صريحة.
- يمسح `code.select()` التمييزات؛ ويمسح `code.style(spans=[])` تجاوزات المقاطع.
