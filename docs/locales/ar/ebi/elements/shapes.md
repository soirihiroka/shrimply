# الأشكال والأيقونات

## المسارات المتجهية

استخدم `Path` لرسم الخطوط المتعددة والأقواس الدائرية والأشكال المتجهية المغلقة. يبدأ كل مقطع من حيث انتهى المقطع السابق: يرسم `{to = [x, y]}` خطًا مستقيمًا، ويمسح `{center = [cx, cy], sweep = angle}` قوسًا حول `center` (تمسح الزوايا الموجبة في اتجاه عقارب الساعة؛ وترسم `360deg` دائرة كاملة).

```ebi-demo-open
mut head = 0.25

Path(start=[-110pt, -24pt], segments=[
    {to=[-58pt, -24pt]},
    {center=[-58pt, 0pt], sweep=90deg},
    {to=[-34pt, 32pt]},
], width=6pt, cap="round", fill=Color("blue2"))

Path(position=[18pt, 0pt], start=[26pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, fill=Color("purple3"))

Path(position=[102pt, 0pt], start=[28pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, width=5pt, cap="round", progress=head, span=0.35, fill=Color("orange3"))

animate(head, to=1, duration=1.8s, ease="linear")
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
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | الفهرس | `variant` |
| --- | --- | --- |
| `"adw"` (افتراضي) | Adwaita وGNOME Icon Development Kit | `"symbolic"` (لاحقة `-symbolic` اختيارية في `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (افتراضي)، `"filled"`، `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (افتراضي)، `"rounded"`، `"sharp"`، `"outlined-filled"`، `"rounded-filled"`، `"sharp-filled"` |

حدّد بُعدًا واحدًا (`width` أو `height`) للتحجيم التناسبي، أو حدّد البُعدين معًا لتوسيط الأيقونة داخل ذلك الصندوق مع الحفاظ على نسبة العرض إلى الارتفاع. يمكنك أيضًا استدعاء `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
