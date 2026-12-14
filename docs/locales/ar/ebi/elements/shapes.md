# الأشكال والأيقونات

استخدم `Path` لرسم الخطوط والأقواس والدوائر والأشكال المغلقة. يبدأ كل مقطع من نقطة النهاية السابقة. يحدّد الخط نقطة نهايته باستخدام `to`، بينما يحدّد القوس مركزه وزاوية مسحه باستخدام `center` و`sweep`. وتحدّد المسافة من النقطة الحالية إلى المركز نصف القطر. تمسح الزوايا الموجبة في اتجاه عقارب الساعة، والزوايا السالبة عكس اتجاه عقارب الساعة، وتشكّل 360 درجة دائرة كاملة.

```ebi-demo-open
Path(start = [-52pt, -24pt], segments = [
    {to = [0pt, -24pt]},
    {center = [0pt, 0pt], sweep = 90deg},
    {to = [24pt, 32pt]},
], width = 6pt, cap = "round", fill = Color("blue2"))

Path(position = [95pt, 0pt], start = [24pt, 0pt],
    segments = [{center = [0pt, 0pt], sweep = 360deg}],
    closed = true, fill = Color("purple3"))
```

يستخدم المسار المفتوح حدًّا بسمك 1pt افتراضيًا؛ عيّن `width` لتغييره. أما المسار المغلق فيصل بين نقطتيه الأولى والأخيرة ويملأ المساحة المحصورة ما لم تحدّد سمكًا للحد. تقبل الخاصية `cap` القيم `"butt"` (افتراضيًا) أو `"round"` أو `"square"`. وتقبل الخاصية `join` القيم `"round"` (افتراضيًا) أو `"bevel"` أو `"miter"`.

استخدم [الألوان والتدرجات](../types/colors.md) للتعبئة و[أساليب التحريك](../animation.md#animation-methods) لتحريك المسارات أو إظهارها تدريجيًا. واستخدم `Box` للعناصر المستطيلة التي تحتاج أيضًا إلى تخطيط أو زوايا دائرية.

## الأيقونات

استخدم `Icon` للرسم من مجموعة أيقونات مدمجة. استخدم `fill` أو أدوات التدرج لتلوين الرسم، بما في ذلك خطوطه. الأيقونات عبارة عن مسارات متجهة وتتغيّر أبعادها مع المشهد.

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | الرسوميات | `variant` |
| --- | --- | --- |
| `adw` (افتراضي) | Adwaita وحزمة GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular` (افتراضي)، `filled`، `light` |
| `material` | Google Material Symbols | `outlined` (افتراضي)، `rounded`، `sharp`، `outlined-filled`، `rounded-filled`، `sharp-filled` |

تقبل أسماء Adwaita اللاحقة الاختيارية `-symbolic`. وتستخدم Fluent وMaterial أسماء مثل `mail` و`arrow_left` و`calendar_month`. يختلف التوافر حسب الأيقونة والنوع. تدعم واجهة برمجة التطبيقات الرسوميات المبنية على المسارات، وتُبلغ عن خطأ للأيقونات التي تتطلب صورًا مضمّنة أو تأثيرات SVG.

تأخذ الأيقونة حجمها المصدري افتراضيًا. عيّن `width` أو `height` لتغيير حجمها تناسبيًا. وإذا عُيّن كلاهما، يتمركز الرسم داخل الإطار مع الحفاظ على نسبة العرض إلى الارتفاع. تقبل الأيقونات خصائص التخطيط والتحريك المعتادة للعناصر، بما في ذلك العتامة والدوران والمقياس. ويمكنك أيضًا استدعاء `Icon("search", set = "material", width = 24pt, fill = Color("blue2"))`.
