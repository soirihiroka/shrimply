# الرسوم البيانية

أنشئ أنظمة إحداثيات باستخدام `Axes()` أو `NumberPlane()`، ثم ثبّت المنحنيات
أو مخططات التشتت أو التوزيعات أو خرائط الحرارة أو الأسطح ثلاثية الأبعاد بوصفها
عناصر Ebi.

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
let amplitude = reflect(1)
fn wave(x: Number, phase: Number): Number {
    return amplitude * sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
animate(phase, to=TAU, duration=3s, ease="linear")
```

في النطاقات من الشكل `[min, max, step]`، يحدّد `step` تباعد علامات التدريج على
المحاور وتباعد أخذ العينات على الدوال المرسومة. ويأخذ كل من `x_length`
و`y_length` قيَم طول مثل `320pt`.

## المقاييس المشتركة والفئات والتواريخ

شارك نسخ `LinearScale` أو `CategoryScale` أو `DateTimeScale` عبر اللوحات بحيث
تصطف القيَم معًا، باستخدام `Grid(spans=...)` ومحور `Axis` مشترك:

```ebi-scene
scenes/scales.ebi
```

- تحوّل `scale_input(scale, text)` سلاسل الفئات أو الطوابع الزمنية إلى إحداثيات
  بيانات عددية؛ وتُحوّل `scale_value(scale, value)` قيَم البيانات إلى مواضع
  نقطية.
- يوسّط `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` الفئات
  ضمن نطاقات متساوية تبدأ عند `0`.
- يقبل `DateTimeScale` تواريخ بصيغة `YYYY-MM-DD` أو طوابع زمنية بصيغة RFC 3339
  بالتوقيت العالمي المنسّق (UTC)؛ نسّق علامات التدريج على `Axis` باستخدام
  `format="%Y-%m-%d"` أو `"%H:%M:%S%.3f"`.

## خرائط الحرارة وخطوط الكنتور

تقوم `Heatmap` و`ContourPlot` و`Histogram2D` و`Hexbin` بربط البيانات ثنائية
الأبعاد عبر `ColorScale` (حيث `palette`: `"viridis"` أو `"plasma"` أو
`"inferno"` أو `"magma"` أو `"turbo"` أو `"coolwarm"` أو `"gray"`؛
و`normalization`: `"linear"` أو `"log"`) و`ColorBar` اختياري (تأخذ
`color_value(scale, value)` عيّنة لون مباشرة):

```ebi-scene
scenes/heatmap.ebi
```

| الرسم البياني | بيانات الإدخال |
| --- | --- |
| `Heatmap` | مصفوفة مستطيلة من الصفوف العددية (قيمة واحدة لكل خلية). |
| `ContourPlot` | شبكة عينات بحجم 2×2 فأكثر مع قيَم `levels` تصاعدية (`filled=true` يظلّل النطاقات). |
| `Histogram2D` | سجلات `{x, y}` مقسّمة إلى فئات ضمن `bins=[columns, rows]`. |
| `Hexbin` | سجلات `{x, y}` مقسّمة عبر شبكتين سداسيتين متداخلتين. |

## أدلة الرسوم البيانية

- <span id="plot-functions-data-and-annotations"></span>[الدوال والبيانات](charts/functions-and-data.md): محاور ثنائية الأبعاد، ومنحنيات، وشبكات قابلة للتشويه، ورسوم متعددة المسارات، وإشارات حيّة.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[التوزيعات والسلاسل](charts/distributions.md): المدرجات التكرارية، وتقديرات الكثافة، ومخططات الصندوق والكمان، والرسوم متعددة السلاسل.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[الرسوم ثلاثية الأبعاد والحقول](charts/3d-plots.md): `ThreeDAxes`، والأسطح، وخطوط الانسياب، والحقول المتجهة.
