# التخطيط

`Box` هو حاوية التخطيط متعددة الأغراض والمستطيل ذو الزوايا المستديرة في Ebi. يرتّب العناصر الفرعية بتدفق flexbox، ويقصّ المحتوى الفائض ويمرّره، ويشارك أدوات الطباعة والفيض والتحجيم مع [النص والخطوط](layout/text.md) و[الشيفرة البرمجية](code.md) و[الرياضيات (TeX)](layout/tex.md).

لمعالجات السطح (`Material.*`) وتأثيرات بكسل وحدة معالجة الرسوميات (`Effect`) على الصناديق، راجع [المواد والتأثيرات](graphics/materials-and-effects.md). ولتخطيط الإجراءات عبر الزمن باستخدام نموذج التدفق نفسه، راجع [التحريك](animation.md).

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


## ترتيب العناصر الفرعية

يكون `Box` العادي شفافًا، ويملأ العرض المتاح، ويكدّس عناصره الفرعية عموديًا. تؤدي إضافة `flex-row` (أو `flex`) إلى التبديل إلى تدفق flex أفقي، بينما تبدّل `flex-col` إلى تدفق flex عمودي. تنكمش حاوية flex التي لا تحمل عرضًا صريحًا لتناسب محتواها؛ أضف `w-full` عندما يجب أن تمتد على كامل عرض العنصر الأب.

| الأداة المساعدة أو السمة | التأثير |
| --- | --- |
| `flex-row` (`flex`)، `flex-col` | اتجاه flex أفقي أو عمودي (`flex_direction`). |
| `gap-8`، `p-16` | المسافة بين العناصر الفرعية (`gap`) أو داخل الصندوق (`padding`). |
| `items-start`، `items-center`، `items-end` | المحاذاة على المحور العرضي (`align={Align.Center}`). |
| `justify-start`، `justify-center`، `justify-end`، `justify-between`، `justify-around` | التوزيع على المحور الرئيسي (`justify={Justify.SpaceBetween}`). |
| `grow`، `grow-0`، `shrink`، `shrink-0`، `basis-80`، `flex-1`، `flex-none` | التمدد والانكماش والحجم الابتدائي على المحور الرئيسي (`flex_grow`، `flex_shrink`، `flex_basis`). |
| `flex-wrap` | لف العناصر الفرعية إلى أسطر إضافية عند نفاد المساحة (`wrap=true`). |

## الحجم والمحاذاة والموضع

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

- يحدّد `w-240` و`h-100` الأبعاد بالنقاط. يتمدد `w-full` و`h-full` إلى `100%` من صندوق محتوى العنصر الأب (أو اللوحة في المستوى الأعلى)؛ أضف `shrink-0` داخل صف flex لمنع الانكماش. تعمل الأدوات النسبية مثل `w-28%` مباشرة على الوسوم أيضًا.
- يثبّت `x_align={Align.Center}` و`y_align={Align.End}` العنصر داخل موضعه المخصص، بينما يزيحه `position={[x, y]}` بأطوال أو نسب مئوية.
- يركّب `absolute` (`position_mode="absolute"`) العنصر فوق غيره دون حجز مساحة في تدفق العنصر الأب (`relative` هو الافتراضي).
- استدعِ `bg(Color("dark5"))` (بما في ذلك مع لون تفاعلي `sig`) لتعيين لون خلفية المشهد؛ واستخدم `bg(Color("transparent"))` للتركيب الشفاف فوق المسارات السفلية في Shrimply.

## أدوات التنسيق المساعدة

تقبل وسوم XML سمات مساعدة موجزة تتحول مباشرة إلى معاملات عنصر ذات أنواع محددة. تتجاوز السمات الصريحة `name={value}` دائمًا القيم الافتراضية للأدوات المساعدة.

| الفئة | الأدوات المساعدة | تتحول إلى |
| --- | --- | --- |
| إعدادات السطح المسبقة | `card`، `raised`، `pill`، `suggested`، `destructive` | قيم مُعدة مسبقًا لـ `radius` و`fill` و`padding` (`card` = نصف قطر وحشوة 12pt على `card_bg_dark`؛ `pill` = استدارة كاملة + حشوة 8pt). |
| نصف قطر الزوايا | `rounded-none`، `rounded-sm` (4pt)، `rounded` (8pt)، `rounded-lg` (12pt)، `rounded-xl` (18pt)، `rounded-full`، `rounded-N` | `radius` بالنقاط (أو `"full"`). اجمعها مع `corner_style="continuous"` على `Box` للحصول على زوايا مستمرة (squircle). |
| التعبئة والتدرجات | `bg-COLOR`، `bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | تعبئة صلبة `fill` أو `LinearGradient`؛ راجع [الألوان والتدرجات](graphics.md#linear-gradients). |
| الحدود | `border` (1pt)، `border-N`، `border-COLOR` | `border_width` بالنقاط و`border_color`. |
| التحجيم والتباعد | `w-N`، `w-N%`، `w-full`، `h-N`، `h-N%`، `h-full`، `basis-N`، `p-N`، `gap-N` | `width` و`height` و`flex_basis` و`padding` و`gap`. |
| الطباعة | `text-sm` (12pt)، `text-base` (16pt)، `text-lg` (20pt)، `text-xl` (24pt)، `title` (32pt)، `text-COLOR` | `font_size` و`fill` للنص؛ راجع [النص والخطوط](layout/text.md). |
| الالتفاف والفيض | `whitespace-*`، `wrap-*`، `overflow-*`، `overflow-x-*`، `overflow-y-*` | قواعد التفاف النص وقصّ التمرير. |

## الفيض والتمرير

اضبط `overflow` (أو `overflow_x` و`overflow_y`) على `Box` لقصّ العناصر الفرعية وتحريك إزاحات التمرير:

- `"auto"`: إظهار شريط تمرير عند فيض المحتوى
- `"scroll"`: إظهار شريط تمرير دائمًا
- `"hidden"`: قصّ المحتوى والتمرير برمجيًا دون شريط تمرير
- `"visible"`: السماح للعناصر الفرعية بالامتداد خارج الصندوق (يجب أن يكون كلا المحورين `"visible"`)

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

مرّر `to` لكلا المحورين، أو `x` أو `y` لمحور واحد، أو `line` / `range` على كتلة [الشيفرة البرمجية](code.md) (أرقام أسطر تبدأ من 1). اربط `scroll={offset}` بعدة عروض وحرّك `offset` باستخدام `animate(...)` لتمريرها بتزامن تام.

## الإرفاق واستعلامات التخطيط

استخدم `Attach` لإبقاء تعليق توضيحي أو شارة أو تسمية مرتبطة بعنصر آخر أثناء تحركه أو تغير حجمه أو دورانه:

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

يضع `Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])` منتصف الحافة السفلية لـ `badge` على ارتفاع 6 نقاط فوق منتصف الحافة العلوية لـ `card` باستخدام حدوده المحاذية للمحاور بعد التخطيط والدوران (باستثناء العناصر الفرعية الفائضة) ويركّب كلا العنصرين. اترك `child.position` عند الصفر وحرّك `offset` للحركة النسبية. لعرض تفاعلي يجمع بين `Attach` وكاميرا ثنائية الأبعاد متحركة، راجع [المشاهد ثنائية وثلاثية الأبعاد](elements/scenes.md#2d-scenes-and-cameras).

لفحص هندسة التخطيط الابتدائية الثابتة قبل التركيب (باستثناء مسارات التحريك):

| الدالة | القيمة المُرجعة |
| --- | --- |
| `element_bounds(item, within=group)` | نقطتا `{min, max}` بالنسبة إلى مركز اللوحة. |
| `element_anchor(item, at=[50%, 50%], within=group)` | نقطة عند موضع ارتكاز نسبي على حدود `item`. |
| `local_to_world(item, point, within=group)` | تحوّل من إحداثيات `item` المحلية (نقطة الأصل أعلى اليسار في `Box`) إلى إحداثيات اللوحة. |
| `world_to_local(item, point, within=group)` | التحويل العكسي من إحداثيات اللوحة إلى إحداثيات `item` المحلية. |

يؤدي حذف `within` إلى تخطيط `item` بمعزل عن غيره.
