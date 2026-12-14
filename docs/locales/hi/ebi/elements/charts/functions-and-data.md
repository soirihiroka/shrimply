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

अवलोकन एक बार में एक वर्ष के क्रम में फ़ेड-इन होते हैं। प्रत्येक बिंदु 2012 और 2015 के बीच
सिएटल के 1,461 मौसम अवलोकनों में से एक के दैनिक न्यूनतम और अधिकतम तापमान को जोड़ता है।
[Vega Datasets के माध्यम से NOAA डेटा](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

`read<List<WeatherDay>>` प्रोजेक्ट के सापेक्ष पाथ या HTTP(S) URL स्वीकार करता है। डेटा
फ़ॉर्मैट चुनने के लिए Ebi URL के पाथ एक्सटेंशन का उपयोग करता है। एक सीमित इन-मेमोरी कैश
हॉट रीलोड के दौरान डाउनलोड का पुनः उपयोग करता है। सेशन को रीस्टार्ट करने पर वे फिर से फ़ेच
होते हैं। ब्राउज़र में, जब सर्वर किसी भिन्न ओरिजिन पर हो, तो उसे क्रॉस-ओरिजिन फ़ेच की
अनुमति देनी चाहिए।

| उपयोग करें | क्या बनाने के लिए |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | कार्टेशियन अक्ष, आयताकार ग्रिड, पोलर गाइड या कॉम्प्लेक्स प्लेन। इसे दिखाने के लिए `frame()` कॉल करें। |
| `NumberLine`, `UnitInterval` | एक अकेला लेबल किया हुआ क्षैतिज अक्ष। |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | कोई फ़ंक्शन, `[x, y]` लौटाने वाला फ़ंक्शन, या रेडियन में कोण के फ़ंक्शन के रूप में त्रिज्या। |
| `ax.plot_implicit_curve(f)` | `x*x + y*y - 1 = 0` जैसा लेवल सेट, जिसमें डिफ़ॉल्ट रूप से `level=0` होता है। |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | रेखा, मार्कर या बार। प्रत्येक निर्देशांक युग्म `[x, y]` होता है। |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | अक्ष तक या `bounded_function` तक का क्षेत्रफल। |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | अवकलज (डेरिवेटिव), निचले रेंज अंतबिंदु से समाकलन (इंटीग्रल), या राइज़ और रन के साथ सीकेंट। |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | गाइड्स और एनोटेशन। |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | मूलबिंदु से तीर, वेक्टर फ़ील्ड से सैंपल किए गए तीर, या उस फ़ील्ड से होकर जाने वाले प्रक्षेपवक्र। |

डेटा से किसी Ebi एलिमेंट की स्थिति तय करने के लिए `ax.c2p([x, y])` का उपयोग करें। इसके
विपरीत रूपांतरण के लिए `ax.p2c([x, y])` का उपयोग करें। लॉगरिदमिक अक्ष के लिए `x_log_base`
या `y_log_base` सेट करें और धनात्मक रेंज अंतबिंदु का उपयोग करें। कॉम्प्लेक्स प्लेन पर
`[real, imaginary]` पास करें।

रूलर और टिक लेबल को बाएँ और निचले किनारों पर रखने के लिए `Plot` पर `edge_axes=true` सेट
करें। ग्रिड सीरीज़ के पीछे खींचा जाता है।

डेटा को हिलाने के लिए `ax.plot_line_graph` या `ax.scatter` में `points` को एक सिग्नल पास
करें। फ़ंक्शन प्लॉट के लिए, [वेव उदाहरण](../charts.md) की तरह `parameter=` के साथ कॉलबैक
में दूसरा `Number` पास करें। सैंपल किए गए कर्व और कॉन्टूर निर्माण के समय गणना किए गए बिंदुओं
को बनाए रखते हैं। आप परिणामी एलिमेंट की स्थिति, रोटेशन, स्केल या ओपैसिटी को एनिमेट कर सकते हैं।
