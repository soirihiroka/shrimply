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

[מקור מאגר הנתונים](https://vega.github.io/vega-datasets/datasets/seattle_weather/).

## בחירת תרשים סטטיסטי

`LinearScale` ממפה `domain` של נתונים (או `DataRange(values)`) לטווח נקודות
`range`.

| אלמנט | מה מציג |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | ספירות/צפיפות בתאים, צפיפות גרעין, עקומה נורמלית או פונקציית התפלגות מצטברת אמפירית (ECDF). |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | רבעונים או צפיפות משוקפת (`width`, `bandwidth`, `vertical=false`). |
| `Scatter`, `LinePlot`, `StemPlot` | נקודות, קווים מחוברים (`interpolation="step" | "step_before" | "step_mid"`) או גבעולים. |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | שטח עד קו הבסיס, רצועת `[low, high]` או פסי שגיאה `{x, low, high}` (`cap_size=0pt` מסתיר את הקצוות). |
| `BarChart`, `StackedAreaPlot`, `PieChart` | עמודות קטגוריות, סדרות מוערמות ותרשימי עוגה או טבעת (`0 < inner_radius < radius`). |
| `Axis`, `Grid`, `Legend` | סרגלים עצמאיים, קווי סריג ומקראים. |

## השוואת סדרות קשורות

```ebi-scene
../scenes/series.ebi
```

- `BarChart` מקבל רשימה או מטריצה של שורות סדרה (`stacked=true` מערים ערכים
  חיוביים ושליליים בנפרד; `horizontal=true` משתמש ב-`x_range`).
- `StackedAreaPlot` מערים שורות אי-שליליות מעל רשימת `x` עולה משותפת.
- `PieChart` מציג חלקים אי-שליליים; הגדירו `inner_radius` לתרשים טבעת.
