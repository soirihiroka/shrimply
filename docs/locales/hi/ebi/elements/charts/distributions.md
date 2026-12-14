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

ये बार 2012 से 2015 के बीच सिएटल के 1,461 दैनिक अधिकतम तापमानों को समूहबद्ध करते हैं।
समूह बदलने के लिए **Bins** समायोजित करें या नारंगी डेंसिटी कर्व अवलोकनों को कितना स्मूद
करता है यह बदलने के लिए **Bandwidth** समायोजित करें। [Vega Datasets के माध्यम से NOAA डेटा](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

## प्लॉट चुनें

| उपयोग करें | क्या दिखाने के लिए |
| --- | --- |
| `Scatter`, `LinePlot` | अलग-अलग बिंदु या एक जुड़ी हुई सीरीज़। |
| `AreaPlot`, `BandPlot` | किसी सीरीज़ के नीचे का क्षेत्र या उसके `low` और `high` मानों के बीच का क्षेत्र। |
| `BoxPlot`, `BoxSummary(values)` | चतुर्थक (क्वार्टाइल) द्वारा सारांशित एक डिस्ट्रीब्यूशन। |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | बिन्स, एक स्मूद किया गया एस्टिमेट, नॉर्मल मॉडल, या संचयी (क्यूमुलेटिव) अवलोकन। |
| `Axis`, `Grid`, `Legend` | टिक्स, ग्रिड रेखाएँ और लेबल। |

`LinearScale` किसी डेटा `domain` को निर्देशांक `range` पर मैप करता है। डेटा से डोमेन
प्राप्त करने के लिए `DataRange(values)` का उपयोग करें। सीधे सूचियाँ पास करें, या
[DataFrames और SQL](../../types/dataframes-and-sql.md) के साथ रिकॉर्ड्स को ट्रांसफ़ॉर्म
करें और `.to_list()` कॉल करें।
