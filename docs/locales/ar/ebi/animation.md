# التحريك

يرتّب Ebi الرسوم المتحركة عبر الزمن بالطريقة نفسها التي يرتّب بها [Box](layout.md) العناصر في المساحة. يقوم `Animation` بجدولة عناصره الفرعية؛ إذ تأخذ خصائصه `gap` و`padding` و`margin` مددًا زمنية مثل `250ms`، بينما تستمر الأشكال في استخدام النقاط أو النسب المئوية لتحديد مواضعها.

```ebi-demo-open
fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} font_weight={650} fill="light1" position={[x, 37%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let rise = [0%, -44%]
let fall = [0%, 44%]

fn bob(item: Element, leg: Duration): Animation {
    return <Animation flow="sequence">
        {item.shift(rise, duration=leg, ease="smootherstep")}
        {item.shift(fall, duration=leg, ease="smootherstep")}
    </Animation>
}

fn square(x: Percent, color: Color): Element {
    return <Box w-32 h-32 rounded-6 fill={color} position={[x, 16%]}
        x_align={Align.Center} y_align={Align.Center} />
}

let blue = square(-33%, Color("blue3"))
let violet = square(-11%, Color("purple3"))
let orange = square(11%, Color("orange2"))
let green = square(33%, Color("green3"))

<Animation>
    {caption(-33%, "Parallel")}
    {caption(-11%, "Sequence")}
    {caption(11%, "Offset")}
    {caption(33%, "Repeat")}
    {blue}{violet}{orange}{green}
</Animation>

<Animation duration={3s}>
    <Animation flow="parallel">
        {bob(blue, 950ms)}
        {blue.rotate_to(180deg, duration=1.9s, ease="linear")}
    </Animation>
    <Animation flow="sequence" padding={150ms} gap={180ms}>
        {violet.shift(rise, duration=650ms, ease="smootherstep")}
        <Animation margin_start={150ms}>
            {violet.rotate_to(180deg, duration=650ms, ease="linear")}
        </Animation>
        {violet.shift(fall, duration=650ms, ease="smootherstep")}
    </Animation>
    <Animation position_mode="absolute" offset={750ms}>
        {bob(orange, 650ms)}
    </Animation>
    {bob(green, 350ms).repeat(4)}
</Animation>
```


## التدفق والتباعد

| عنصر التحكم | التأثير في الخط الزمني |
| --- | --- |
| `flow="parallel"` | تعمل العناصر الفرعية معًا افتراضيًا، ولكل منها مدته الخاصة. تأخذ المجموعة ذات الحجم التلقائي أطول مدى ضمن التدفق مضافًا إليه الحشو الخاص بها. |
| `flow="sequence"` | تعمل العناصر الفرعية بالترتيب. كما تعمل عبارات التحريك على المستوى الأعلى بالترتيب نفسه. |
| `gap` | تُدرج زمنًا فاصلًا بين العناصر الفرعية المتجاورة في التسلسل. |
| `stagger={150ms}` | في التدفق المتوازي، يضيف 150ms إلى تأخير بدء كل عنصر فرعي متتالٍ. تحتفظ العناصر الفرعية المطلقة بتوقيتها الخاص ولا تُحتسب ضمن التأخير. |
| `padding`، `padding_start`، `padding_end` | تحجز وقتًا في بداية المجموعة ونهايتها. يضبط `padding` كلا الجانبين، ويمكن للسمات الخاصة بكل جانب تجاوزه. |
| `margin`، `margin_start`، `margin_end` | تحجز وقتًا حول العنصر الفرعي ضمن تدفق العنصر الأب. يضبط `margin` كلا الجانبين. |
| `wait(500ms)` | تضيف وقفة صريحة كعنصر فرعي أو كعبارة على المستوى الأعلى. |
| `wait_until("reveal", at=2s)` | يُبقي المشهد الحالي منتظرًا حتى ثانيتين من بداية مصدر Ebi. |


### المزامنة مع السرد الصوتي

استخدم `wait_until` مباشرة في السكربت الرئيسي، مرة واحدة لكل اسم حرفي فريد. يجب أن تأتي الإشارة عند انتهاء التحريك السابق أو بعده. يبدأ الإجراء التالي عند الإشارة، لذا فإن تعديل وقفة سابقة يترك الإشارات اللاحقة في أوقاتها المحددة.

```ebi-scene
scenes/cues.ebi
```

في Shrimply، اسحب الاسم على طول أسفل مقطع Ebi لتغيير وقته لهذا المقطع. ينطبق المؤشر على إطار المشروع ويبقى ضمن الوقفات المتاحة. أفلت لحفظ تعديل واحد، أو تراجع لاستعادة وقته السابق. لمقابض قص المقطع الأولوية عند الحواف. تظهر التسميات في التمريرة الأصلية على المستوى الأعلى. يمكنك أيضًا تعديل الوقت في الفاحص، بما في ذلك عندما تكون التسميات متقاربة جدًا بحيث لا تظهر. تقبل CLI تجاوزًا للمدة مثل `--set cue.reveal='"3/2s"'`.

## محاذاة العمل ضمن مدة ثابتة

اضبط `duration` للمجموعة لمنحها نافذة زمنية. واستخدم `justify` لتوزيع الوقت الفائض داخل تلك النافذة، بعد احتساب الحشو والفجوات والهوامش. يمتلك كل مربع أدناه الارتفاع والعودة نفسيهما، ونافذة مدتها ثلاث ثوانٍ.

```ebi-demo-open
type Alignment = "start" | "center" | "end" | "between" | "around" | "evenly"

fn compare(x: Percent, mode: Alignment): Animation {
    let tile = <Box w-22 h-22 rounded-5 bg-blue3 position={[x, 20%]}
        x_align={Align.Center} y_align={Align.Center} />
    return <Animation>
        <Text font_size={10pt} fill="light1" position={[x, 39%]}
            x_align={Align.Center} y_align={Align.Center}>{mode}</Text>
        {tile}
        <Animation flow="sequence" duration={3s} justify={mode}>
            {tile.shift([0%, -50%], duration=550ms, ease="smootherstep")}
            {tile.shift([0%, 50%], duration=550ms, ease="smootherstep")}
        </Animation>
    </Animation>
}

<Animation>
    {compare(-40%, "start")}
    {compare(-24%, "center")}
    {compare(-8%, "end")}
    {compare(8%, "between")}
    {compare(24%, "around")}
    {compare(40%, "evenly")}
</Animation>
```

- تضع `start` و`center` و`end` التسلسل ككتلة واحدة. وفي التدفق المتوازي، تحاذي `center` و`end` كل عنصر فرعي مع النافذة على حدة.
- تضع `between` كل الوقت الفائض بين الحركات، لذا يقضي ذلك المربع أطول وقت في الأعلى.
- تمنح `around` الحواف الخارجية نصف مقدار الوقت الفائض الممنوح للمسافة بين الحركات. بينما تمنح `evenly` كل مسافة الحصة نفسها.

## تحجيم المجموعة وإزاحتها واقتصاصها

| عنصر التحكم | التأثير في الخط الزمني |
| --- | --- |
| `duration="auto"` | القيمة الافتراضية. تقيس العناصر الفرعية الموجودة ضمن التدفق في المجموعة. |
| `duration="match_parent"` | تستخدم مدة محتوى العنصر الأب المقيّد بعد خصم الحشو وهوامش العنصر الفرعي. امنح العنصر الأب مدة ثابتة أو مدة محسوبة من العنصر الأب الخاص به. |
| `offset` | تزيح العنصر الفرعي أبكر أو أبطأ عن بدايته المجدولة. ويحتفظ العنصر النسبي بموضعه الأصلي في التسلسل. |
| `position_mode="absolute"` | تضع العنصر الفرعي بدءًا من بداية محتوى العنصر الأب، مضافًا إليها إزاحته وهامشه البادئ. ولا يشغل أي زمن في تدفق العنصر الأب. |
| `overflow="hidden"` | القيمة الافتراضية. تقتص إجراءات العناصر الفرعية عند حدود نافذة المجموعة. وتحتفظ الحركة المقتصّة بالقيمة التي بلغتها عند الحد. |
| `overflow="visible"` | تتيح للعناصر الفرعية مواصلة العمل بعد نافذة المجموعة، ضمن أي حدود زمنية محيطة. |


```ebi-demo-open
fn marker(x: Percent, color: Color): Element {
    return <Box w-30 h-30 rounded-6 fill={color} position={[x, 18%]}
        x_align={Align.Center} y_align={Align.Center} />
}

fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} fill="light1" position={[x, 39%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let blue = marker(-33%, Color("blue3"))
let purple = marker(-11%, Color("purple3"))
let orange = marker(11%, Color("orange2"))
let green = marker(33%, Color("green3"))
let rise = [0%, -46%]
let fall = [0%, 46%]

fn round_trip(item: Element, clipping: "hidden" | "visible"): Animation {
    return <Animation flow="sequence" duration={1.5s} overflow={clipping}>
        {item.shift(rise, duration=1s, ease="linear")}
        {item.shift(fall, duration=1s, ease="linear")}
    </Animation>
}

<Animation>
    {caption(-33%, "Fill time")}
    {caption(-11%, "Start early")}
    {caption(11%, "Clip")}
    {caption(33%, "Overflow")}
    {blue}{purple}{orange}{green}
</Animation>

<Animation duration={3s} padding={250ms}>
    <Animation duration="match_parent" target={blue}>
        <MoveTo to={Curve(points=[[-33%, 18%], [-33%, -28%], [-33%, 18%]])}
            duration="match_parent" ease="linear" />
    </Animation>
    <Animation flow="sequence" padding_start={250ms} gap={150ms}>
        <Animation offset={-250ms}>
            {purple.shift(rise, duration=750ms, ease="linear")}
        </Animation>
        {purple.shift(fall, duration=750ms, ease="linear")}
    </Animation>
    {round_trip(orange, "hidden")}
    {round_trip(green, "visible")}
</Animation>
```

## إعادة استخدام خطة وتكرارها

أسند `Animation` إلى متغير أو أرجعه من دالة، ثم ضعه حيث تريد تشغيله. تُرجع دالة `bob` في العرض التوضيحي تسلسلًا. ويشغّله `bob(green, 350ms).repeat(4)` أربع مرات بالتوازي مع الكائنات الأخرى. استخدم `.repeat(forever)` لتكرار دورة موجبة ومحدودة تستمر في العمل؛ ويمكن لنافذة محيطة ثابتة أن تقتص حلقة غير محدودة. استخدم `wait(forever)` لتثبيت الإطار الحالي إلى أجل غير مسمى.

## توابع التحريك

استدعِ هذه التوابع على عنصر أو على قائمة من العناصر. يُظهر الإجراء هدفه عند بدئه. ولإظهار عنصر بصري في وقت أبكر، ضع اسمه أو شيفرة XML الخاصة به مباشرةً في السكربت أو كعنصر فرعي داخل `Animation`. اضبط `duration` و`ease` حسب الحاجة. المدة الافتراضية هي `300ms`. وتكون دالة التسهيل الافتراضية للحركة هي `"spring"`، بينما تكون للتلاشي والتعبئة والإظهار هي `"smootherstep"`.

| التابع | التأثير |
| --- | --- |
| `move_to([x, y])`، `shift([dx, dy])` | تحديد موضع أو إضافة إزاحة. استخدم الأطوال أو النسب المئوية. |
| `rotate_to(angle)`، `scale_to(number)` | التدوير أو تغيير الحجم. يدور `Box` حول مركز مستطيل التخطيط المحسوب له. |
| `transform_to(to)` | يحوّل شكلًا إلى شكل هدف مع الاحتفاظ بهوية المستقبِل. |
| `transform_from_copy(from)` | يحرّك المستقبِل انطلاقًا من نسخة من المصدر، مع إبقاء المصدر في مكانه. |
| `fill_to(color)` | تغيير التعبئة. |
| `fade_in()`، `fade_out()` | تحريك الشفافية. |
| `create()`، `uncreate()` | رسم مخطط متجهي أو مسحه. |
| `write()`، `unwrite()` | تتبّع مخطط وتعبئته أو مسحه. |
| `grow_from_center()`، `shrink_to_center()` | تغيير حجم عنصر ثابت الحجم، متمركز، وغير مدوّر. |
| `expand_x(origin=50%)`، `stretch_x_to(number, origin=50%)` | الإظهار أو التحجيم أفقيًا انطلاقًا من نقطة أصل. |
| `ripple(origin=[0.5, 0.5], tint=..., grain=1)` | تشغيل موجة ضغط عابرة عبر `Box` (من `[0, 0]` أعلى اليسار إلى `[1, 1]` أسفل اليمين؛ المدة الافتراضية `825ms`). |

استخدم `animate(input, to=value, duration=1s)` لتغيير [متغير قابل للتعديل](variables.md). ومرّر `curve=` للتحريك عبر [الإطارات المفتاحية](types/curves.md).

### وسوم XML للتحريك

لكل دالة تحريك عنصر وسمٌ مطابق يبدأ بحرف كبير (مثل `<MoveTo>` و`<Shift>` و`<RotateTo>` و`<ScaleTo>` و`<FadeIn>` و`<FadeOut>` و`<FillTo>` و`<Create>` و`<Write>` و`<TransformTo>` و`<Ripple>`) يرث `target={element}` من مجموعة `<Animation target={...}>` المحيطة (كما في مثال `duration="match_parent"` أعلاه).

### تحويل الأشكال

```ebi-scene
scenes/transform.ebi
```


مرّر قوائم متساوية الحجم لتحويل عدة أشكال معًا. يتبع الاقتران ترتيب القائمة. مع `match_shapes=true`، تقترن الهندسة المحلية المتطابقة أولًا، مع تجاهل الموضع والدوران والمقياس واللون، ثم تقترن الأشكال المتبقية بالترتيب.

استخدم عناصر `Path` ثابتة أو عناصر `Box` فارغة بأطوال ثابتة وتعبئات مصمتة. اقرن الخطوط المفتوحة بخطوط مفتوحة، والخطوط المغلقة بخطوط مغلقة، والأشكال المعبأة بأشكال معبأة. استخدم الإحداثيات الأبوية والمحاذاة ونمط الحد والإطار والتأثيرات والتمدد والإظهار نفسها لكل زوج. لمسار مُوسّط، اضبط كلتا محاذاتي Box على `Align.Center`. اترك الحشو والقص والمواد على Box حاوٍ. يتحكم التحويل في الشكل والموضع والدوران والمقياس والتعبئة والشفافية معًا.

## الفحوصات البصرية

استخدم `assert(inside_canvas(card), at=1s)` لاكتشاف أي عنصر خارج الشاشة. وتشمل العلاقات الأخرى `above` و`below` و`left_of` و`right_of` و`contains` و`overlaps` و`disjoint` و`touches`. على سبيل المثال، يختبر `always(one.above(two))` التحريك بأكمله.
