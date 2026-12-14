# התפלגויות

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

העמודות מקבצות את 1,461 הטמפרטורות היומיות המרביות בסיאטל בין השנים 2012
ל-2015. התאימו את **Bins** כדי לשנות את הקבוצות, או את **Bandwidth** כדי
לשנות עד כמה עקומת הצפיפות הכתומה מחליקה את התצפיות. [נתוני NOAA באמצעות Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

## בחירת תרשים

| שימוש | להצגת |
| --- | --- |
| `Scatter`, `LinePlot` | נקודות בודדות או סדרה מחוברת. |
| `AreaPlot`, `BandPlot` | השטח שמתחת לסדרה או שבין ערכי `low` ו-`high` שלה. |
| `BoxPlot`, `BoxSummary(values)` | התפלגות המסוכמת לפי רבעונים. |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | קבוצות (bins), אמידה מוחלקת, מודל נורמלי או תצפיות מצטברות. |
| `Axis`, `Grid`, `Legend` | שנתות, קווי סריג ותוויות. |

`LinearScale` ממפה תחום נתונים (`domain`) לטווח קואורדינטות (`range`). השתמשו ב-`DataRange(values)` כדי לקבל תחום מתוך הנתונים. העבירו רשימות ישירות, או בצעו טרנספורמציה לרשומות עם [DataFrames ו-SQL](../../types/dataframes-and-sql.md) וקראו ל-`.to_list()`.
