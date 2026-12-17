# التوزيعات

```ebi-demo-open
type WeatherDay = {
    date: String, precipitation: Number, temp_max: Number,
    temp_min: Number, wind: Number, weather: String
}
let url = "https://raw.githubusercontent.com/vega/vega/main/docs/data/seattle-weather.csv"
let days = read<List<WeatherDay>>(url)
let highs = days.map(fn (day: WeatherDay): Number { return day.temp_max })
let bins = reflect(18)
let bandwidth = reflect(2)
let xs = LinearScale(domain=[-5, 40], range=[-180pt, 180pt])
let ys = LinearScale(domain=[0, 0.08], range=[80pt, -80pt])
let bars = <Histogram values={highs} bins={bins} normalization="density" x_scale={xs} y_scale={ys} fill="blue4"/>
let estimate = <DensityPlot values={highs} bandwidth={bandwidth} x_scale={xs} y_scale={ys} fill="orange3" shade={false}/>
let ax = NumberPlane(x_range=[-5, 40, 5], y_range=[0, 0.08, 0.02], x_length=360pt, y_length=160pt)
<Plot axes={ax} edge_axes={true} font_size={10pt}>
    {bars}
    {estimate}
</Plot>
<Text text="Density" position={[-180pt, -98pt]} font_size={12pt}/>
<Text text="Daily high (°C)" position={[0pt, 104pt]} font_size={12pt}/>
estimate.create(duration=1s)
wait(500ms)
estimate.uncreate(duration=1s)
```

[مصدر مجموعة البيانات](https://vega.github.io/vega-datasets/datasets/seattle_weather/).

## اختيار رسم إحصائي

يربط `LinearScale` مجال بيانات `domain` (أو `DataRange(values)`) بنطاق نقطي
`range`.

| العنصر | ما يعرضه |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | التكرارات/الكثافة المجمّعة في فئات، أو كثافة النواة، أو المنحنى الطبيعي، أو دالة التوزيع التراكمي التجريبية. |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | الرُبيعيّات أو الكثافة المعكوسة (`width`، `bandwidth`، `vertical=false`). |
| `Scatter`, `LinePlot`, `StemPlot` | النقاط، أو الخطوط المتصلة (`interpolation="step" | "step_before" | "step_mid"`)، أو الجذوع. |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | المساحة حتى خط الأساس، أو نطاق `[low, high]`، أو أشرطة الخطأ `{x, low, high}` (يُخفي `cap_size=0pt` الأطراف). |
| `BarChart`, `StackedAreaPlot`, `PieChart` | أعمدة الفئات، والسلاسل المكدّسة، والمخططات الدائرية أو الحلقية (`0 < inner_radius < radius`). |
| `Axis`, `Grid`, `Legend` | مساطر مستقلة وخطوط شبكة ووسائل إيضاح. |

## مقارنة السلاسل المرتبطة

```ebi-scene
../scenes/series.ebi
```

- يقبل `BarChart` قائمة أو مصفوفة من صفوف السلاسل (يكدّس `stacked=true` القيَم
  الموجبة والسالبة على حدة؛ ويستخدم `horizontal=true` المعامل `x_range`).
- يكدّس `StackedAreaPlot` الصفوف غير السالبة فوق قائمة `x` تصاعدية مشتركة.
- يعرض `PieChart` الحصص غير السالبة؛ عيّن `inner_radius` للحصول على مخطط حلقي.
