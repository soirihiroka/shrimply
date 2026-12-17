# النص

يعرض `Text` طباعة متعددة الأسطر ومنسّقة تشارك في [تخطيط Box](../layout.md) وتدعم تعديلات المحتوى المتحركة وتبديل الخطوط والمؤشرات المرئية.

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


## الالتفاف والمسافات البيضاء

يستخدم `Text` القيمة `whitespace-normal` افتراضيًا (بينما تستخدم [الشيفرة البرمجية](../code.md) القيمة `whitespace-pre`). طبّق أداة مساعدة مباشرة على `Text` أو ورّثها من `Box` محيط، أو اربط `white_space={mode}` للتبديل ديناميكيًا:

| الأداة المساعدة | المسافات وعلامات الجدولة | فواصل الأسطر الصريحة | يلتف عند حافة الصندوق |
| --- | --- | --- | --- |
| `whitespace-normal` | دمج | دمج | نعم |
| `whitespace-pre-wrap` | إبقاء | إبقاء | نعم |
| `whitespace-pre-line` | دمج | إبقاء | نعم |
| `whitespace-nowrap` | دمج | دمج | لا |
| `whitespace-pre` | إبقاء | إبقاء | لا |

أضف `wrap-anywhere` أو `wrap-break-word` (`overflow_wrap`) لكسر الكلمات الطويلة التي تتجاوز عرضًا ثابتًا، و`overflow-x-hidden` لقصّ الفيض الأفقي.

## الخطوط والأوزان

- يحدّد `Font(["Bricolage Grotesque", "sans-serif"])` مكدس خطوط بديلة مرتبًا من الخطوط المثبّتة أو المضمّنة أو خطوط Google Fonts البعيدة، أو مسار ملف خط نسبي. يستخدم `Text` القيمة `Font(["sans-serif"])` افتراضيًا، وتستخدم [الشيفرة البرمجية](../code.md) القيمة `Font(["monospace"])`.
- اضبط `font_size={24pt}` (أو `text-sm`، `text-base`، `text-lg`، `text-xl`، `title`) و`font_weight={650}` (من `1` إلى `1000`، الافتراضي `400`؛ تستكمل الخطوط المتغيرة الأوزان الوسيطة بسلاسة).
- اضبط `fill="light1"` أو `text-blue2` أو [تدرجًا خطيًا](../graphics.md#linear-gradients).

## تحرير النص والمؤشرات

استخدم `.edit(...)` لاستبدال نص عنصر `Text` أو خطه `Font` على الخط الزمني، وأرفق قيم `TextCursor` لعرض مؤشر واحد أو أكثر بإحداثيات `(row, column)` تبدأ من 1:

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

- يحافظ `"type"` على البادئة المشتركة، ويمسح للخلف حتى أول اختلاف، ثم يكتب المحارف الجديدة.
- ينقل `"morph"` المحارف الباقية إلى مواضعها الجديدة مع تلاشي المحارف المحذوفة وظهور المحارف المضافة تدريجيًا.
- استدعِ `line.edit(font=new_font)` دون `text` لتبديل الخطوط في موضعها (أو اربط `font={sig_font}` عندما يكون النص نفسه مدفوعًا بإشارة).
- مرّر `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]` على `Text` أو [الشيفرة البرمجية](../code.md) (يحدّد `"bar"` نقطة إدراج، ويغطي `"block"` خلية المحرف).
