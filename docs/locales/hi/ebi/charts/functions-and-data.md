# फ़ंक्शन और डेटा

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

`read<List<T>>(path)` सापेक्ष पथ या URL से CSV, JSON या YAML रिकॉर्ड लोड करता है।
([डेटासेट स्रोत](https://vega.github.io/vega-datasets/datasets/seattle_weather/).)

## अक्ष और 2D प्लॉट्स

| संरचना | क्या बनाती है |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | कार्तीय अक्ष, निर्देशांक ग्रिड, ध्रुवीय गाइड या सम्मिश्र तल (`[real, imag]`)। `Plot` के बाहर माउंट करते समय `.frame()` कॉल करें। |
| `NumberLine`, `UnitInterval` | एकल क्षैतिज अक्ष। |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`, `[x, y] = f(t)`, या रेडियन में ध्रुवीय `r = f(theta)` (`0..1` में `progress` और `span` आंशिक पैरामीट्रिक/ध्रुवीय कर्व बनाते हैं)। |
| `ax.plot_implicit_curve(f, level=0)` | अंतर्निहित कर्व `f(x, y) = level`। |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | `[x, y]` युग्मों से पॉलीलाइन, स्कैटर बिंदु या बार। |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | अक्ष तक या `bounded_function` तक का क्षेत्रफल। |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | अवकलज, निचली सीमा से समाकलन या सीकेंट ढलान त्रिभुज। |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | निर्देशांक गाइड और लेबल। |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | मूल बिंदु से वेक्टर, 2D तीर क्षेत्र या 2D स्ट्रीमलाइंस। |

- `ax.c2p([x, y])` और `ax.p2c([px, py])` डेटा निर्देशांकों और कैनवास बिंदुओं के बीच रूपांतरण करते हैं।
- लॉगरिदमिक अक्षों (धनात्मक रेंज) के लिए `x_log_base` या `y_log_base` सेट करें, और बाएँ व निचले किनारों पर रूलर रखने के लिए `Plot` पर `edge_axes=true` सेट करें।

## विकृत होने वाले ग्रिड और पथ

`ax.deform_grid(f)` और `ax.deform_path(f, points=..., closed=true)` `progress` के
`0` से `1` तक बढ़ने पर ग्रिड रेखाओं या पॉलीलाइन को `f([x, y]) -> [x2, y2]` के
अनुसार मोड़ते हैं (तीखे मोड़ों के लिए `samples=32` बढ़ाएँ):

```ebi-scene
../scenes/deform.ebi
```

## एकाधिक ट्रेस की तुलना करें

`ax.plot_line_collection(lines, colors=..., y_offset=...)` वैकल्पिक ऊर्ध्वाधर अंतर
के साथ एकाधिक `[x, y]` ट्रेस बनाता है। `ax.scatter` प्रति बिंदु `colors` और `radii`
सूचियाँ (या एकल `fill` और `radius`) स्वीकार करता है:

```ebi-scene
../scenes/dense.ebi
```

## डेटा को एनिमेट करें

`points`, `level`, `dx`, `x` या `bandwidth` में सिग्नल पास करें (`bins` और
`samples` जैसी गिनतियों को पूर्णांक रखते हुए), या अक्षों और सीरीज़ को एक साथ ज़ूम
करने के लिए `sig ax = Axes(x_range=[-extent, extent])` बाइंड करें। सैंपल किए गए
फ़ंक्शन के लिए, कॉलबैक में एक लाइव अंतिम `Number` तर्क भेजने हेतु `parameter=value`
पास करें:

```ebi-scene
../scenes/live_contour.ebi
```
