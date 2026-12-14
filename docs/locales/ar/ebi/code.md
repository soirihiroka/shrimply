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

تتبع المعاينة تسلسل تحرير بأسلوب Vim. يبدأ `v` تحديدًا على مستوى المحارف،
ويمدّده `l`، ويستبدل `:%s` مطابقة التعبير النمطي، بينما يغلق `zc` ويفتح `zo` طيّ
`summarize`. غيّر `replacement` أو جرّب `effect = "morph"` في المصدر.

امنح المصدر المضمّن السمة `lang` ومرّره بصيغة `code={source}` أو كمحتوى XML
حرفي. استخدم `src="file.py"` لتحميل ملف نسبته إلى مصدر المشهد.
تتيح لك الأبعاد الثابتة [التمرير](elements/box.md#scrolling) أو [التفاف الأسطر الطويلة](elements/text.md).

يستخدم العنصر `Code` خطًا أحادي العرض افتراضيًا، بينما يستخدم العنصر `Text` خطًا غير مذنّب (sans-serif) افتراضيًا.

يقبل كلاهما قائمة من المؤشرات. يبدأ ترقيم الأسطر والأعمدة من 1. يحدّد المؤشر `"bar"`
نقطة الإدراج، بينما يغطي المؤشر `"block"` المحرف التالي
افتراضيًا. اضبط `color` أو `width` أو `radius` لتخصيص أيّ من الشكلين.

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## الترقيع والتحرير

تسمّي `CodeStyle` و`CodeTheme` و`CodeSpan` السجلات التي تُرجعها الدوال البانية
ذات الأسماء نفسها. تكون المدة الافتراضية لـ `Text.edit` و`Code.edit` هي `0s`،
وللطيّ والفتح `100ms`، ولبقية التوابع المؤقّتة `300ms`.
اضبط `ease` لتغيير إيقاع
التحرير المؤقّت؛ وقيمتها الافتراضية هي `"spring"`.

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

استخدم `edit(text, font=...)` على عنصر `Text` أو `Code` لاستبدال
محتواه على الخط الزمني. واستخدم `edit(font=...)` لتغيير الخط مع الإبقاء على
النص الحالي. أما النص الموجّه بإشارة، فاربط الخط بإشارة لتغييره
بمرور الوقت. يبرز عنصر `Code` النص البديل بلُغته
الحالية. استخدم `selection.edit(code=...)` لاستبدال نطاق في المصدر، أو مرّر
سلسلة فروقات موحّدة (unified diff) إلى `code.patch(patch=...)`. يقبل كلا التابعين
ملف استبدال أو ملف ترقيع عبر `src=...` بدلًا من المحتوى المضمّن.
حدّد `file` عندما يتضمن ملف الفروقات تغييرات لعدة ملفات.

* `type` يحتفظ بالبادئة المشتركة للمقطع المتغيّر، ثم يحذف للخلف حتى أول اختلاف، ثم يكتب النص البديل.
* `morph` يحرّك النص الباقي ويُلاشي المحارف الداخلة أو الخارجة تدريجيًا.

النوع `EditAnimation` هو `"type" | "morph"`. وتأخذ التوابع المؤقّتة قيمة `Easing` مثل `"linear"` أو `"smooth"`.

## تحديد نطاق

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

يتطلب `range` محدّدًا ومطابقة فريدة. أما `ranges` فيُرجع جميع المطابقات،
وقد تكون فارغة؛ ويتوفر `occurrence` في `range` فقط.

| المحدّد | المعنى |
| --- | --- |
| `name="WorkQueue.push"` | اسم التصريح المؤهّل؛ ويعمل الاسم المجرد الفريد أيضًا. |
| `level=2` | العمق النحوي. |
| `line=24, end_line=28` | مجال أسطر المصدر. |
| `line=24, column=8, length=5` | نص داخل سطر من المصدر. |
| `character=120, length=8` | نص عند إزاحة محارف عامة. |
| `regex="return [0-9]+", occurrence=2` | مطابقة تعبير نمطي؛ استخدم السلاسل الخام لأقواس التعبير النمطي المعقوفة. |
| `within=code.range(name="WorkQueue")` | قصر محدّد آخر على هذا المجال. |

يبدأ ترقيم الأسطر والأعمدة والمحارف والتكرارات من 1. يشمل المحدّد `end_line`
ذلك السطر نفسه؛ بينما تكون نقاط نهاية `CodeRange` المُرجعة غير شاملة (exclusive).
تنتمي النطاقات المقيّدة إلى عرض/مراجعة واحدة. أعد الاستعلام بعد تطبيق الترقيع؛ إذ تُحسم
السلاسل المضمّنة عند وضع حركتها.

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

يستخدم الطيّ والفتح الأولان `"collapse"` و`"expand"` افتراضيًا، حيث يتغير
الارتفاع المرئي للمتن مع تحرك الأسطر أدناه. ويستخدم الزوج الثاني `"fade"`
للتلاشي المتقاطع بين التخطيطات. جرّب `alternate = "morph"` لتحريك النص الباقي
وملاشاة الأجزاء المتغيّرة.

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

تؤثر عمليات الطيّ في نطاق واحد على نحو مستقل. ويختار التحديد بالسطر أو بالتعبير النمطي
أعمق نطاق حاوٍ له. وتعمل خيارات الحركة نفسها مع
`code.fold(range=selection)` و`code.unfold(range=selection)`.

يقبل `CodeStyle` التعبئة، والخلفية، والعتامة، والخط العريض، والمائل، والتسطير،
والشطب؛ بينما يطبّق `CodeTheme` قواعد الالتقاط المسماة، ويتجاوز `CodeSpan`
نطاقات المصدر الصريحة. وتكون الأولوية للمقاطع اللاحقة. يمسح `code.select()` التحديد؛
ويمسح `code.style(spans=[])` تجاوزات المقاطع.

اضبط `selection` في `CodeTheme` للتحكم في لون التمييز وشفافيته (alpha)،
و`selection_radius` للتحكم في نصف قطر زواياه. استخدم
`code.style(theme=..., duration=...)` لتحريك أيّ من التغييرين أثناء تحديد
نطاق. واضبط `inactive_opacity=1` لإبقاء الشيفرة المحيطة بعتامة كاملة.

تكون أرقام الأسطر ومؤشرات النطاق مخفية افتراضيًا. حرّك ظهورها باستخدام
`code.style(line_numbers=true, scope_indicators=true)`. تدور أسهم النطاق
عند الطيّ. يجب تغيير الخاصية المملوكة لإشارة عبر مُدخلها،
بدلًا من كاتب تنسيق أو ترقيع ثانٍ.

اللغات المضمّنة: Ebi وPython وRust وJavaScript وTypeScript وTSX وC/C++ وJSON
وBash وTOML وYAML وSQL والنص العادي. تبقى الشيفرة غير الصالحة المعروضة مرئية
مع تشخيصات الأخطاء النحوية.
