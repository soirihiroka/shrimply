# النص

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

تستمر اللوحة في الضيق والاتساع مع تغير قواعد التفاف النص. راقب المسافات بعد *First*، وفاصل السطر قبل *Second*، وموضع انقسام الكلمة الطويلة.

تحافظ علامات الاقتباس الثلاثية على فواصل الأسطر والمسافات. استدعِ `.trim()` لإزالة المسافات البيضاء من كلا طرفي السلسلة النصية. استخدم `r"""` عندما تريد معاملة الأقواس المعقوفة كنص حرفي.

## اختر قاعدة الالتفاف

يبدأ `Text` بالقيمة `whitespace-normal`. طبّق أداة مساعدة على النص أو على عنصر `Box` الأب، أو اربط `white_space={mode}` لتغيير القاعدة أثناء التحريك.

| الأداة المساعدة | المسافات وعلامات الجدولة | فواصل الأسطر الصريحة | يلتف عند حافة الصندوق |
| --- | --- | --- | --- |
| `whitespace-normal` | دمج | دمج | نعم |
| `whitespace-pre-wrap` | إبقاء | إبقاء | نعم |
| `whitespace-pre-line` | دمج | إبقاء | نعم |
| `whitespace-nowrap` | دمج | دمج | لا |
| `whitespace-pre` | إبقاء | إبقاء | لا |

استخدم `wrap-anywhere` أو `wrap-break-word` لكسر كلمة طويلة قد تتجاوز عرضًا ثابتًا. لقص الفائض، استخدم `overflow-x-hidden`. يستخدم [Code](../code.md) القيمة `whitespace-pre` افتراضيًا ويحتفظ بأرقام أسطر المصدر عند التفاف السطر.

## اختر خطًا

اضبط `font_size={24pt}` و `font={Font(["sans-serif"])}` لتحديد عائلة الخط وحجمه.

اضبط `font_weight={650}` للحصول على نص أثقل. يتراوح الوزن من 1 إلى 1000 والافتراضي هو 400. يمكن للخطوط المتغيرة استخدام أوزان تقع بين أنماطها المسماة.
