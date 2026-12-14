# الدوال والبيانات

```ebi-demo-open
type WeatherDay = {
    date: String, precipitation: Number, temp_max: Number,
    temp_min: Number, wind: Number, weather: String
}
let url = "https://raw.githubusercontent.com/vega/vega/main/docs/data/seattle-weather.csv"
let days = read<List<WeatherDay>>(url)
let ax = NumberPlane(x_range=[-10, 20, 5], y_range=[-5, 40, 5], x_length=330pt, y_length=200pt)
let dates = days.map(fn (day: WeatherDay): String { return day.date })
let points = days.map(fn (day: WeatherDay): List<Number, 2> {
    return [day.temp_min, day.temp_max]
})
let years = [2012, 2013, 2014, 2015].map(fn (year: Number): Element {
    let start = dates.bisect_left("{year}-01-01")
    let end = dates.bisect_left("{year + 1}-01-01")
    return ax.scatter(points.slice(start=start, end=end), radius=1.5pt, fill=Color("blue2"))
})
<Plot axes={ax} edge_axes={true}/>
<Text text="Daily high (°C)" position={[-165pt, -116pt]} font_size={12pt}/>
<Text text="Daily low (°C)" position={[0pt, 125pt]} font_size={12pt}/>
for observations in years {
    observations.fade_in(duration=500ms)
}
wait(1200ms)
years.fade_out(duration=500ms)
```

تظهر المشاهدات تدريجيًا سنةً تلو الأخرى. تقرن كل نقطة بين درجتي الحرارة الدنيا والعليا اليوميتين من إحدى مشاهدات طقس سياتل البالغ عددها 1,461 مشاهدة بين عامي 2012 و2015. [بيانات NOAA عبر Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

تقبل `read<List<WeatherDay>>` مسارًا نسبيًا بالنسبة للمشروع أو عنوان URL من نوع HTTP(S). تستخدم Ebi امتداد مسار عنوان URL لتحديد تنسيق البيانات. وتعيد ذاكرة تخزين مؤقت محدودة في الذاكرة استخدام التنزيلات عبر عمليات إعادة التحميل السريع، بينما يؤدي إعادة تشغيل الجلسة إلى جلبها مجددًا.
في المتصفح، يجب أن يسمح الخادم بعمليات الجلب عبر الأصول المختلفة عندما يكون على أصل مختلف.

| استخدم | لرسم |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | محاور ديكارتية، أو شبكة مستطيلة، أو أدلة قطبية، أو مستوى مركب. استدعِ `frame()` لإظهارها. |
| `NumberLine`, `UnitInterval` | محور أفقي واحد مزوّد بتسميات. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | دالة، أو دالة تُرجع `[x, y]`، أو نصف قطر كدالة للزاوية بالراديان. |
| `ax.plot_implicit_curve(f)` | مجموعة مستوى مثل `x*x + y*y - 1 = 0`، مع تعيين `level=0` افتراضيًا. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | خط، أو علامات نقطية، أو أعمدة. كل زوج إحداثيات هو `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | المساحة المحصورة حتى المحور أو حتى `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | مشتقة، أو تكامل يبدأ من الحد الأدنى للنطاق، أو قاطع مع مقدار الارتفاع والامتداد الأفقي. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | أدلة إرشادية وتسميات توضيحية. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | سهم من نقطة الأصل، أو أسهم مأخوذة كعينات من حقل متجهي، أو مسارات انسيابية عبر ذلك الحقل. |

استخدم `ax.c2p([x, y])` لتحديد موضع عنصر Ebi انطلاقًا من البيانات، واستخدم `ax.p2c([x, y])` للعملية العكسية. للمحور اللوغاريتمي، عيّن `x_log_base` أو `y_log_base` واستخدم حدود نطاق موجبة. وعلى المستوى المركب، مرّر `[real, imaginary]`.

عيّن `edge_axes=true` على `Plot` لوضع المساطر وتسميات التدريج بمحاذاة الحافتين اليسرى والسفلية. تُرسم الشبكة خلف سلاسل البيانات.

مرّر إشارة إلى `points` في `ax.plot_line_graph` أو `ax.scatter` لتحريك البيانات. وبالنسبة لرسم دالة، مرّر قيمة `Number` ثانية إلى دالة الاستدعاء باستخدام `parameter=` كما في [مثال الموجة](../charts.md). تحتفظ المنحنيات وخطوط الكفاف المأخوذة بالعينات بالنقاط المحسوبة عند الإنشاء. ويمكنك تحريك موضع العنصر الناتج أو دورانه أو مقياسه أو عتامه.
