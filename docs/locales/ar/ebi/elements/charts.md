# الرسوم البيانية

ابدأ باستخدام `Axes()` لرسم بياني أو `NumberPlane()` لشبكة. تضع الإحداثيات
نفسها المنحنيات والعلامات والأدلة والتسميات. وتُعد هذه العناصر المرئية
عناصر Ebi يمكنك وضعها وتحريكها.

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

غيّر **السعة** لترى المنحنى والعلامة يتحركان معاً، إذ يستمدان
إحداثياتهما من الإشارة نفسها. يؤدي تحريك `Plot` إلى تحريك محاوره
وجميع عناصره الفرعية معاً. كما يمكن تركيب كل سلسلة وتحريكها
كعنصر مستقل. يستخدم الرسم البياني نطاق المحور السيني ما لم تمنحه `x_range` منفصلاً.
وبالنسبة للمحاور، تمثل القيمة الثالثة في النطاق خطوة التدريج، بينما تتحكم في نطاق أخذ العينات للرسم البياني بخطوة أخذ العينات.
تحدد أطوال Ebi مثل `320pt` قيمتي `x_length` و`y_length`.

## أدلة الرسوم البيانية

- <span id="plot-functions-data-and-annotations"></span>يغطي [الدوال والبيانات](charts/functions-and-data.md) المحاور والمنحنيات والنقاط والتعليقات التوضيحية.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>يغطي [التوزيعات](charts/distributions.md) المدرجات التكرارية وتقديرات الكثافة والرسوم الإحصائية.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>يغطي [الرسوم ثلاثية الأبعاد](charts/3d-plots.md) المسارات ثلاثية الأبعاد والأسطح وحقول التدفق والحقول المتجهة.
