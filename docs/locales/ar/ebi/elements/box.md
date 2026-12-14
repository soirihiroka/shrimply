# الصندوق والتخطيط

```ebi-demo-open
fn tiles(): List<Element> {
    return [
        <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-purple3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-orange3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-green3/>,
    ]
}

let row_count = 4
let label_height = 15pt
let section_gap = 5pt

fn caption(label: String): Element {
    return <Text text-sm height={label_height} fill="light1">{label}</Text>
}

mut compression = 0
sig row_width = 100% - 42% * compression
sig row_height = 32pt - 6pt * compression
sig column_width = 100% - 18% * compression
sig column_height = row_count * row_height + (row_count - 1) * (label_height + 2 * section_gap)

<Box w-94% h-244 p-10 gap-12 flex-row items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Box w-70% shrink-0 flex-col gap={section_gap}>
        {caption("Fixed gap")}
        <Box width={row_width} height={row_height} p-6 flex-row gap-10 items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space between")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-between items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space around")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-around items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Row growth")}
        <Box width={row_width} height={row_height} p-6 gap-10 flex-row rounded-8 bg-dark3>
            <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>
            <Box basis-48 grow h-full rounded-5 bg-purple3/>
            <Box basis-52 flex_grow={2} h-full rounded-5 bg-orange3/>
            <Box w-26 h-full shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
    <Box grow flex-col gap={section_gap}>
        {caption("Column growth")}
        <Box width={column_width} height={column_height} p-6 gap-6 flex-col items-center rounded-8 bg-dark3>
            <Box w-26 h-18 shrink-0 rounded-5 bg-blue3/>
            <Box w-26 basis-60 grow rounded-5 bg-purple3/>
            <Box w-26 basis-60 flex_grow={2} rounded-5 bg-orange3/>
            <Box w-26 h-18 shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
</Box>

wait(450ms)
animate(compression, to=1, duration=1100ms, ease="smootherstep")
wait(450ms)
animate(compression, to=0, duration=1100ms, ease="smootherstep")
```

عند تغيير حجم الصناديق، يحافظ `gap-10` على مسافة 10 نقاط بين مربعات الصف الأول.
يوزع `justify-between` المساحة المتاحة بين المربعات. ومع `justify-around`،
تكون الفجوات الخارجية بنصف عرض الفجوات بين المربعات.

في أمثلة التمدد، يحافظ المربعان الأزرق والأخضر على حجمهما على المحور الرئيسي
باستخدام `shrink-0`. يبدأ المربعان البنفسجي والبرتقالي من أحجام `basis-*` الخاصة بهما
ويتقلصان عند نفاد المساحة. وعند توفر مساحة للتمدد، يأخذ البرتقالي ضعف المساحة
الإضافية التي يأخذها البنفسجي. يغير هذا العرض في الصف والارتفاع في العمود.

استخدم [التحريك](../animation.md) لتنسيق توقيت تشغيل الإجراءات. تستخدم الفجوات والحشوة الخاصة به مدداً زمنية.

## ترتيب العناصر الفرعية

يكون `Box` شفافاً افتراضياً ويكدّس عناصره الفرعية عمودياً. يملأ `Box` العادي العرض المتاح ويأخذ ارتفاعه من عناصره الفرعية. استخدم `flex-row` للتدفق الأفقي أو `flex-col` للتدفق المرن العمودي. يتلاءم صندوق مرن بدون عرض محدد مع محتوياته ضمن العرض المتاح. أضف `w-full` لملء تلك المساحة.

| سمات مفيدة | التأثير |
| --- | --- |
| `gap-8`, `p-16` | إضافة مسافة بين العناصر الفرعية أو حول المحتويات. |
| `items-start`, `items-center`, `items-end` | محاذاة العناصر الفرعية عبر محور التدفق. |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | توزيع العناصر الفرعية على طول محور التدفق. |
| `grow`, `shrink`, `basis-80` | التحكم في كيفية استخدام العنصر الفرعي للمساحة المتاحة. |
| `flex-wrap` | بدء صف أو عمود جديد عند نفاد المساحة أمام العناصر الفرعية. |

## تحجيم العناصر وموضعها

```ebi-demo-open
fn tile(width: Length, color: Color): Element {
    return <Box width={width} h-26 shrink-0 rounded-5 fill={color}/>
}

mut wrap_width = 100%

<Box w-94% p-12 gap-7 flex-col items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Text text-sm fill="light1">Fixed, growing, and percentage widths</Text>
    <Box w-full h-42 p-6 gap-6 flex-row rounded-8 bg-dark3>
        <Box w-66 h-full shrink-0 rounded-5 bg-blue4 flex-row items-center justify-center>
            <Text text-sm fill="light1">66pt</Text>
        </Box>
        <Box basis-48 grow h-full rounded-5 bg-purple4 flex-row items-center justify-center>
            <Text text-sm fill="light1">Grow</Text>
        </Box>
        <Box w-28% h-full rounded-5 bg-green5 flex-row items-center justify-center>
            <Text text-sm fill="light1">28%</Text>
        </Box>
    </Box>
    <Text text-sm fill="light1">Wrapping fixed-width tiles</Text>
    <Box width={wrap_width} p-6 gap-6 flex-row flex-wrap rounded-8 bg-dark3>
        {tile(50pt, Color("blue3"))}
        {tile(66pt, Color("purple3"))}
        {tile(42pt, Color("orange3"))}
        {tile(58pt, Color("green3"))}
        {tile(46pt, Color("red3"))}
        {tile(62pt, Color("yellow3"))}
    </Box>
</Box>

wait(600ms)
animate(wrap_width, to=55%, duration=900ms, ease="smootherstep")
wait(600ms)
animate(wrap_width, to=100%, duration=900ms, ease="smootherstep")
```

يحافظ المربع الأول على عرضه البالغ 66 نقطة. يبدأ الثاني من أساس قدره 48 نقطة ويتمدد في المساحة الفائضة. يبدأ الثالث عند 28% من عرض محتوى الصف. في الصف الثاني، ينقل `flex-wrap` المربعات إلى أسطر جديدة كلما ضاق الحاوي.

استخدم `w-240` أو `h-100` لتحديد الحجم بالنقاط. وكما في Tailwind، فإن `w-full` هو اختصار لـ `width={100%}`. وهو يستخدم عرض محتوى العنصر الأب بعد الحشوة، أو عرض اللوحة لعنصر من المستوى الأعلى. في صف مرن يمكنه التقلص لمشاركة المساحة مع العناصر الشقيقة. استخدم `shrink-0` عندما يجب على العنصر الاحتفاظ بعرضه الكامل.

استخدم `width={60%}` للنسب المئوية الأخرى أو `h-full` لملء الارتفاع المحدد للعنصر الأب. تتجاوز السمات الصريحة الأدوات المساعدة.

استخدم `x_align={Align.Center}` أو `y_align={Align.End}` لمحاذاة العنصر نفسه. ويقوم `position={[x, y]}` بإزاحته. يمكن لعنصر فرعي بسمة `absolute` أن يتراكب فوق العناصر الشقيقة دون شغل مساحة في التدفق. للحصول على صندوق مقصوص وقابل للتمرير، راجع [التمرير](#scrolling).

## خامات السطح

يقبل `Box` سمة `material` إلى جانب سمات التخطيط المعتادة الخاصة به.
ينعّم `corner_style="continuous"` الانتقال من كل حافة مستقيمة
إلى الزاوية.

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("yellow1").alpha(24%))
let press_example = <Box w-full h-108 rounded-18 corner_style="continuous" fill="purple5"/>
let highlight = sheen(sweep = sweep, shade = Color("dark4"), shine = Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Press ripple</Text>
        {press_example}
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader = highlight)}/>
    </Box>
</Box>

<Animation flow="parallel">
    {press_example.ripple(tint = Color("purple1").alpha(85%), origin = [0.27, 0.58], grain = 0.65)}
    {animate(progress, to = 1, duration = 1.8s, ease = "linear")}
</Animation>
wait(350ms)
```

- يأخذ `Material.glass` عينات من الرسم السابق في الطبقة نفسها، فيكسر الخلفية
  ويضببها. تستجيب الحافة المضاءة والشطفة الداكنة لسطوع
  الخلفية الملوّنة. اضبط `blur` على الانحراف المعياري الغاوسي بالنقاط،
  و`refraction` على أقصى انحناء بالنقاط. غيّر قيمة ألفا للصبغة لضبط قوتها.
- يشغّل `Material.shader` دالة GPU مباشرة على سطح الصندوق.
  يحدّث معامل `sig` المرتبط المظلّلَ مع تغير الإشارة.
  راجع [دوال GPU](../functions.md#gpu-functions) للاطلاع على حقول `ShaderContext`.

### الورق

يعرض `Material.paper` أليافاً دقيقة وضوضاء تدرّج خافتة على ورقة
ملساء. اضبط `color` للون الأساسي للورقة، و`grain` من 0 إلى 1 لقوة
الملمس، و`scale` من 0.01 إلى 100 لتحجيم الملمس. يتحرك التشطيب
ويدور مع الصندوق الخاص به.

اضبط `seed` على عدد صحيح للحصول على نمط قابل للتكرار. وتمزج البذور الكسرية
بين الأنماط المجاورة. يحرّك الورق الأزرق أدناه قيمة `seed` من 0
إلى 2 ثم يعود.

```ebi-demo-open
let white = Material.paper()
let blue = Color("blue1")
mut seed = 0
sig blue_paper = Material.paper(color = blue, seed = seed)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Paper</Text>
        <Box w-full h-144 rounded-4 material={white}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Blue paper</Text>
        <Box w-full h-144 rounded-4 material={blue_paper}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-144 rounded-4 material={Material.eggshell(color = blue)}/>
    </Box>
</Box>

animate(seed, to = 2, duration = 3s, ease = "linear")
animate(seed, to = 0, duration = 3s, ease = "linear")
```

### قشر البيض

يمنح `Material.eggshell` السطحَ تشطيباً محبّباً دقيقاً مع تباين
لوني ناعم تحت الحبيبات. تستخدم العينة اليمنى اللون الأزرق نفسه
الموجود في الورق بجانبها. يقبل قشر البيض عناصر التحكم نفسها: `color` و`grain` و`scale`.

### الرخام

يرسم `Material.marble` حجراً ذا عروق ناعمة. يُضبط `color` و`vein` افتراضياً على
`light1` و`light5` في Adwaita. يحدد `contrast` قوة العروق من 0 إلى 1
وقيمته الافتراضية 0.35. يحدد `scale` حجم النمط من 0.01 إلى 100، حيث
تعطي القيم الأكبر تباعداً أوسع. تبقى العروق ثابتة بالنسبة للصندوق أثناء
تحركه أو دورانه.

```ebi-demo-open
let cool = Material.marble(color = Color("blue1"), vein = Color("blue5"), contrast = 0.65)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-128 rounded-8 material={Material.marble()}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Blue marble</Text>
        <Box w-full h-128 rounded-8 material={cool}/>
    </Box>
</Box>
```

### التهشير

يرسم `Material.hatches` حزماً متداخلة من ضربات الحبر الدقيقة فوق
تعبئة الصندوق. يضع الإعداد الافتراضي 50 ضربة لكل 100 نقطة، بعرض 0.45 نقطة
لكل منها، في اتجاهات متفاوتة حول `45deg`. غيّر `density` لضبط
التباعد، و`width` لضبط السُمك، و`length` لتغيير مقياس الحزم.
يُنوّع `roughness` اتجاهات الضربات من 0 إلى 1. اضبط
`crosshatch = false` للحصول على مجموعة واحدة من الاتجاهات.

```ebi-demo-open
let ink = Color("dark4").alpha(72%)
<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-128 rounded-8 fill="light2" material={Material.hatches(color = ink)}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">One main angle</Text>
        <Box w-full h-128 rounded-8 fill="light2"
            material={Material.hatches(color = ink, crosshatch = false)}/>
    </Box>
</Box>
```

## تأثيرات التموج

يشغّل `box.ripple()` موجة ضغط عابرة فوق الصندوق. تبدأ من
`origin`، التي تكون افتراضياً في المركز. استخدم `[0, 0]` لأعلى اليسار
أو `[1, 1]` لأسفل اليمين. اضبط `tint` لتغيير اللون و`grain=0`
لإزالة بريق الحواف.

يستغرق الإعداد الافتراضي `825ms` مع ضغطة `fast_out_slow_in` الخاصة بـ Android
وإفلات خطي. اضبط `duration` لتغيير مقياس المرحلتين، أو وفّر
`ease` للتحكم في الموجة عبر التأثير بأكمله. يمكن أن يكون التيسير اسماً
مثل `"linear"` أو [منحنى](../types/curves.md) عددياً يربط الزمن المُطبَّع
بتقدم الموجة من 0 إلى 1.

## التمرير

اضبط `overflow` (أو `overflow_x` و`overflow_y`) على `Box` لقص العناصر الفرعية
وتحريك موضع التمرير:

- `"auto"` — إظهار شريط تمرير عند تجاوز المحتوى
- `"scroll"` — إظهار شريط تمرير دائماً
- `"hidden"` — قص المحتوى والتمرير برمجياً
- `"visible"` — السماح للعناصر الفرعية بالامتداد خارج الصندوق (يجب أن يكون كلا المحورين `"visible"`)

```ebi-demo-open
fn Row(label: String, color: String): Element {
    return <Box shrink-0 p-12 rounded-lg fill={Color(color)}>
        <Text text-lg>{label}</Text>
    </Box>
}

let viewport = <Box w-54% h-52% flex-col p-10 gap-8 rounded-xl bg-card_bg_dark
    overflow-y-auto x_align={Align.Center} y_align={Align.Center}>
    {Row("01 · Start", "blue4")}
    {Row("02 · Keep going", "purple4")}
    {Row("03 · Almost there", "green5")}
    {Row("04 · End", "orange5")}
</Box>
viewport
wait(400ms)
viewport.scroll_to(y=100%, duration=1.3s, ease="smootherstep")
wait(400ms)
viewport.scroll_to(y=0%, duration=1.3s, ease="smootherstep")
```

```ebi-signature
view.scroll_to(
    to?: List<Length, 2> | List<Percent, 2>,
    x?: Length | Percent, y?: Length | Percent,
    line?: Number, range?: CodeRange,
    align: "nearest" | "start" | "center" | "end" = "nearest",
    duration: Duration = 300ms, ease: Easing = "spring"
): Animation
```

استخدم `to` لكلا المحورين، أو `x` أو `y` لمحور واحد، أو `line` / `range` مع
[الشيفرة](../code.md) (تبدأ أرقام الأسطر من 1). اضبط `scroll={offset}` على
عدة عروض وحرّك `offset` باستخدام `animate(...)` لتمريرها بالتزامن.
