# الأشكال والأيقونات

## المسارات المتجهية

استخدم `Path` لرسم الخطوط المتعددة والأقواس الدائرية والأشكال المتجهية المغلقة. يبدأ كل مقطع من حيث انتهى المقطع السابق: يرسم `{to = [x, y]}` خطًا مستقيمًا، ويمسح `{center = [cx, cy], sweep = angle}` قوسًا حول `center` (تمسح الزوايا الموجبة في اتجاه عقارب الساعة؛ وترسم `360deg` دائرة كاملة).

```ebi-demo-open
mut turn = 0.25

let ribbon = Path(
    position = [-145pt, 0pt],
    start = [-38pt, 34pt],
    segments = [
        { to = [-38pt, -12pt] },
        { center = [-19pt, -12pt], sweep = 180deg },
        { to = [0pt, 12pt] },
        { center = [19pt, 12pt], sweep = -180deg },
        { to = [38pt, -34pt] },
    ],
    width = 6pt,
    cap = "round",
    fill = LinearGradient(
        angle = 35deg,
        stops = [{ offset = 0, color = Color("blue2") }, { offset = 1, color = Color("green2") }]
    )
)

let arch = Path(
    position = [0pt, 0pt],
    start = [-32pt, 34pt],
    segments = [
        { to = [-32pt, -2pt] },
        { center = [0pt, -2pt], sweep = 180deg },
        { to = [32pt, 34pt] },
    ],
    closed = true,
    fill = LinearGradient(
        angle = 135deg,
        stops = [{ offset = 0, color = Color("purple2") }, { offset = 1, color = Color("purple4") }]
    )
)

let track = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }],
    closed = true,
    width = 6pt,
    fill = Color("dark2")
)
let sweep = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }, { center = [0pt, 0pt], sweep = 120deg }],
    width = 6pt,
    cap = "round",
    progress = turn,
    span = 0.25,
    fill = Color("orange3")
)

arch
track
sweep
<Animation>
    <Animation flow="sequence">
        {ribbon.create(duration = 1s)}
        {wait(400ms)}
        {ribbon.uncreate(duration = 1s)}
    </Animation>
    <Animation flow="sequence">
        {arch.scale_to(1.12, duration = 1.2s, ease = "smootherstep")}
        {arch.scale_to(1, duration = 1.2s, ease = "smootherstep")}
    </Animation>
    {animate(turn, to = 1, duration = 2.4s, ease = "linear")}
</Animation>
```

- تعتمد المسارات المفتوحة افتراضيًا على حدّ بسُمك `1pt` (`width=1pt`). تصل المسارات المغلقة (`closed=true`) النقطة الأخيرة مجددًا بنقطة `start` وتملأ داخلها ما لم تحدّد سُمك `width` صريحًا للحدّ.
- يقبل `cap` القيم `"butt"` (افتراضي) أو `"round"` أو `"square"`؛ ويقبل `join` القيم `"round"` (افتراضي) أو `"bevel"` أو `"miter"`.
- في أي `Path` مرسوم بحدّ، يحدّد `progress` (`0..1`، الافتراضي `1`) موضع الطرف الأمامي كنسبة من طول المسار، ويحدّد `span` (`0..1`، الافتراضي `1`) طول الأثر المرئي خلفه.
- نسّق المسارات باستخدام [الألوان أو التدرجات الخطية](../graphics.md) وحرّكها عبر [توابع التحريك](../animation.md#animation-methods) مثل `create()` و`write()` و`transform_to(...)`. لتشويه شبكات الإحداثيات والخطوط المتعددة بواسطة دالة تحويل ثنائية الأبعاد، راجع [الشبكات والمسارات القابلة للتشويه](../charts/functions-and-data.md#deformable-grids-and-paths).

## مسارات الحركة

يرسم `TracedPath(marker, window=850ms)` أثرًا قابلًا للبحث يتبع آخر مدة `window` من `marker.position` (الافتراضي `1s`). أدرج `marker` بعد الأثر لرسمه في الأعلى:

```ebi-scene
../scenes/traced_path.ebi
```

- وسّط العلامة (`x_align={Align.Center}`، `y_align={Align.Center}`)، واستخدم إحداثيات النقاط لخاصية `position`، وضع كلا العنصرين في المستوى الأعلى أو داخل `Box` واحد ثابت الحجم مع إضافة `absolute` إلى العلامة (وأبقِ كليهما خارج قوائم `sig` الحية).
- زِد قيمة `samples` (الافتراضي `64`) للحصول على انحناءات أكثر دقة، ونسّق الحدّ باستخدام `width` و`fill` و`opacity` و`cap` و`join`.

## الأيقونات

استخدم `Icon` لتصيير رسومات متجهية قابلة للتحجيم من فهارس الأيقونات المضمّنة في Ebi، ملوّنة عبر `fill` أو [أدوات التدرج](../graphics.md#linear-gradients):

```ebi-demo-open
mut folder_size = 56pt

let folder = <Icon
    name="document-open-symbolic"
    set="adw"
    width={folder_size}
    fill="blue2"
    position={[-135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let mail = <Icon
    name="mail"
    set="fluent"
    variant="filled"
    w-56
    fill="light1"
    position={[0pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let star = <Icon
    name="star"
    set="material"
    variant="rounded"
    w-60
    bg-linear-to-br
    from-yellow1
    to-orange3
    position={[135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>

folder
mail
star

<Animation>
    <Animation flow="sequence">
        <Animation>
            {folder.shift([0pt, -28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(-14deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 84pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
        {wait(200ms)}
        <Animation>
            {folder.shift([0pt, 28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(0deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 56pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
    </Animation>
    <Animation flow="sequence" padding_start={250ms}>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 450ms, ease = "smootherstep")}
            {mail.scale_to(0.85, duration = 450ms, ease = "smootherstep")}
        </Animation>
        <Animation>
            {mail.shift([0pt, -48pt], duration = 650ms, ease = "spring")}
            {mail.scale_to(1.32, duration = 650ms, ease = "spring")}
            {mail.fill_to(Color("green2"), duration = 650ms)}
        </Animation>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 550ms, ease = "smootherstep")}
            {mail.scale_to(1, duration = 550ms, ease = "smootherstep")}
            {mail.fill_to(Color("light1"), duration = 550ms)}
        </Animation>
    </Animation>
    <Animation padding_start={450ms}>
        <Animation flow="sequence">
            <Animation>
                {star.shift([0pt, -26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1.4, duration = 750ms, ease = "smootherstep")}
            </Animation>
            <Animation>
                {star.shift([0pt, 26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1, duration = 750ms, ease = "smootherstep")}
            </Animation>
        </Animation>
        {star.rotate_to(360deg, duration = 1.5s, ease = "smootherstep")}
    </Animation>
</Animation>
```

| `set` | الفهرس | `variant` |
| --- | --- | --- |
| `"adw"` (افتراضي) | Adwaita وGNOME Icon Development Kit | `"symbolic"` (لاحقة `-symbolic` اختيارية في `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (افتراضي)، `"filled"`، `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (افتراضي)، `"rounded"`، `"sharp"`، `"outlined-filled"`، `"rounded-filled"`، `"sharp-filled"` |

حدّد بُعدًا واحدًا (`width` أو `height`) للتحجيم التناسبي، أو حدّد البُعدين معًا لتوسيط الأيقونة داخل ذلك الصندوق مع الحفاظ على نسبة العرض إلى الارتفاع. يمكنك أيضًا استدعاء `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
