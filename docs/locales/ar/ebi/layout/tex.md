# الرياضيات

يرصف `Tex` التدوين الرياضي داخل [Box](../layout.md) باستخدام [RaTeX](https://github.com/erweixin/RaTeX) وفق [بنية KaTeX](https://katex.org/docs/supported).

```ebi-demo-open
let equation = <Tex font_size={24pt} x_align={Align.Center} y_align={Align.Center}>
    \mathbf{A} = \begin{pmatrix} x^2 & \alpha \\ \beta & \frac{1}{2} \end{pmatrix}
</Tex>
equation.write(duration=750ms)
equation.select(part=r"\\alpha", color=Color("blue2"), duration=350ms)
wait(350ms)
equation.edit(r"\\sqrt{y_1}", part=r"\\alpha", duration=900ms)
wait(650ms)
```

## التنضيد والخطوط

- اكتب شيفرة LaTeX متعددة الأسطر مباشرة كمحتوى XML داخل `<Tex>...</Tex>`. عند تمرير تعبير نصي، استخدم سلسلة خامًا (`r"..."`) حتى تبقى الأقواس المعقوفة حرفية، وضاعف كل شرطة مائلة عكسية في LaTeX كما في `Tex(r"\\sum_{i=1}^n i")`.
- يستخدم `Tex` نمط العرض المنفصل افتراضيًا (`display=true`). لفّ الرياضيات المضمّنة ضمن `$...$` / `\(...\)` أو مرّر `display=false`.
- يغيّر `font_size` مقياس الصيغة، ويضبط `color` لون حبر الرياضيات، بينما تضبط `fill` و`padding` والمحاذاة عنصر `Box` المحيط.
- اضبط `font` على `"math"` (الافتراضي) أو `"serif"` أو `"sans-serif"` أو `"monospace"`، واضبط `font_weight` على `400` (عادي) أو `700` (عريض) للرموز غير المنسّقة. تستخدم أوامر LaTeX الصريحة مثل `\mathcal{F}` و`\mathbb{R}` دائمًا خطوط الرموز المخصصة لها.

## تحديد الأجزاء وتحريرها

- استدعِ `equation.select(part=r"\\alpha", color=Color("blue2"))` لتلوين تعبير فرعي كامل (مثل `x^2` أو `\alpha` أو `\frac{1}{2}`)، واستدعِ `equation.select()` لمسح التمييز. مرّر `occurrence=2` لاستهداف المطابقة الثانية وفق ترتيب المصدر.
- استدعِ `equation.edit(new_formula)` لاستبدال التعبير بالكامل، أو أضف `part=...` (واختياريًا `occurrence=...`) لاستبدال جزء واحد فقط. تنزلق الأجزاء غير المتغيرة بسلاسة إلى مواضعها الجديدة، وتتغير أحجام المحددات باستمرار، ويظهر الحبر البديل تدريجيًا بعد تلاشي الحبر المحذوف، ويُمسح أي تحديد نشط تلقائيًا.

## مطابقة الحدود عبر التعديلات

مرّر `matches=[{from=..., to=...}]` إلى `equation.edit(...)` لتوجيه كيفية تقابل الحدود بين الصيغتين القديمة والجديدة. تحدّد السلسلة العادية الظهور الأول؛ بينما يحدّد `{part="x", occurrence=2}` ظهورًا معينًا. يجب أن تكون الأجزاء المتقابلة في كل جانب مرئية وكاملة وغير متداخلة:

```ebi-scene
../scenes/tex_matching.ebi
```
