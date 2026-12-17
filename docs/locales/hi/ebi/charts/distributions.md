# डिस्ट्रीब्यूशन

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

[डेटासेट स्रोत](https://vega.github.io/vega-datasets/datasets/seattle_weather/)।

## सांख्यिकीय प्लॉट चुनें

`LinearScale` किसी डेटा `domain` (या `DataRange(values)`) को बिंदु `range` पर मैप
करता है।

| एलिमेंट | क्या दिखाता है |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | बिन की गई गिनती/घनत्व, कर्नेल घनत्व, सामान्य वक्र या अनुभवजन्य CDF। |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | चतुर्थक या दर्पणित घनत्व (`width`, `bandwidth`, `vertical=false`)। |
| `Scatter`, `LinePlot`, `StemPlot` | बिंदु, जुड़ी रेखाएँ (`interpolation="step" | "step_before" | "step_mid"`) या स्टेम। |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | आधार रेखा तक क्षेत्रफल, `[low, high]` बैंड या `{x, low, high}` एरर बार (`cap_size=0pt` कैप छिपाता है)। |
| `BarChart`, `StackedAreaPlot`, `PieChart` | श्रेणी बार, स्टैक्ड सीरीज़ और पाई या डोनट चार्ट (`0 < inner_radius < radius`)। |
| `Axis`, `Grid`, `Legend` | स्वतंत्र रूलर, ग्रिड रेखाएँ और लेजेंड। |

## संबंधित सीरीज़ की तुलना करें

```ebi-scene
../scenes/series.ebi
```

- `BarChart` सीरीज़ पंक्तियों की सूची या मैट्रिक्स स्वीकार करता है (`stacked=true`
  धनात्मक और ऋणात्मक मानों को अलग-अलग स्टैक करता है; `horizontal=true` में
  `x_range` का उपयोग होता है)।
- `StackedAreaPlot` साझा आरोही `x` सूची पर गैर-ऋणात्मक पंक्तियों को स्टैक करता है।
- `PieChart` गैर-ऋणात्मक हिस्से दर्शाता है; डोनट के लिए `inner_radius` सेट करें।
