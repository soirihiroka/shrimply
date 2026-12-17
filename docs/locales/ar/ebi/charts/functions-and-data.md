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

تحمّل `read<List<T>>(path)` سجلات CSV أو JSON أو YAML من مسار نسبي أو عنوان
URL. ([مصدر مجموعة البيانات](https://vega.github.io/vega-datasets/datasets/seattle_weather/).)

## المحاور والرسوم ثنائية الأبعاد

| البنية | ما ترسمه |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | محاور ديكارتية أو شبكات إحداثية أو أدلة قطبية أو مستويات مركّبة (`[real, imag]`). استدعِ `.frame()` عند التثبيت خارج `Plot`. |
| `NumberLine`, `UnitInterval` | محور أفقي واحد. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)` أو `[x, y] = f(t)` أو القطبية `r = f(theta)` بالراديان (`progress` و`span` ضمن `0..1` ترسم منحنيات بارامترية/قطبية جزئية). |
| `ax.plot_implicit_curve(f, level=0)` | منحنى ضمني `f(x, y) = level`. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | خطوط متعددة الأضلاع أو نقاط تشتت أو أعمدة من أزواج `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | المساحة حتى المحور أو حتى `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | المشتقة أو التكامل من الحد الأدنى أو مثلث ميل القاطع. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | أدلة إحداثية وتسميات. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | متجه من نقطة الأصل أو حقل أسهم ثنائي الأبعاد أو خطوط انسياب ثنائية الأبعاد. |

- تحوّل `ax.c2p([x, y])` و`ax.p2c([px, py])` بين إحداثيات البيانات ونقاط اللوحة.
- عيّن `x_log_base` أو `y_log_base` للمحاور اللوغاريتمية (نطاقات موجبة)، و`edge_axes=true` على `Plot` لوضع المساطر على طول الحافتين اليسرى والسفلى.

## الشبكات والمسارات القابلة للتشويه

تقوم `ax.deform_grid(f)` و`ax.deform_path(f, points=..., closed=true)` بليّ
خطوط الشبكة أو الخطوط متعددة الأضلاع وفق `f([x, y]) -> [x2, y2]` بينما يتحرك
`progress` من `0` إلى `1` (زِد `samples=32` للانحناءات الأشد ضيقًا):

```ebi-scene
../scenes/deform.ebi
```

## مقارنة مسارات متعددة

ترسم `ax.plot_line_collection(lines, colors=..., y_offset=...)` عدة مسارات
`[x, y]` مع فصل عمودي اختياري. وتقبل `ax.scatter` قائمتي `colors` و`radii` لكل
نقطة (أو قيمة واحدة لـ `fill` و`radius`):

```ebi-scene
../scenes/dense.ebi
```

## تحريك البيانات

مرّر إشارات إلى `points` أو `level` أو `dx` أو `x` أو `bandwidth` (مع إبقاء
العدادات مثل `bins` و`samples` أعدادًا صحيحة)، أو اربط
`sig ax = Axes(x_range=[-extent, extent])` لتكبير المحاور والسلاسل معًا. وللدوال
المأخوذة عيناتها، مرّر `parameter=value` لتمرير وسيط `Number` حيّ لاحق إلى دالة
الاستدعاء:

```ebi-scene
../scenes/live_contour.ebi
```
