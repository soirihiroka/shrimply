# פונקציות ונתונים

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

`read<List<T>>(path)` טוענת רשומות CSV, JSON או YAML מנתיב יחסי או מכתובת URL.
([מקור מאגר הנתונים](https://vega.github.io/vega-datasets/datasets/seattle_weather/).)

## צירים ותרשימים דו-ממדיים

| מבנה | מה מצייר |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | צירים קרטזיים, סריגי קואורדינטות, קווי עזר קוטביים או מישורים מרוכבים (`[real, imag]`). קראו ל-`.frame()` בעת עיגון מחוץ ל-`Plot`. |
| `NumberLine`, `UnitInterval` | ציר אופקי יחיד. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`, `[x, y] = f(t)` או קוטבי `r = f(theta)` ברדיאנים (`progress` ו-`span` ב-`0..1` מציירים עקומות פרמטריות/קוטביות חלקיות). |
| `ax.plot_implicit_curve(f, level=0)` | עקומה סתומה `f(x, y) = level`. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | קווים שבורים, נקודות פיזור או עמודות מזוגות `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | שטח עד הציר או עד `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | נגזרת, אינטגרל מהגבול התחתון או משולש שיפוע של מיתר חותך. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | קווי עזר לקואורדינטות ותוויות. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | וקטור מהראשית, שדה חצים דו-ממדי או קווי זרימה דו-ממדיים. |

- `ax.c2p([x, y])` ו-`ax.p2c([px, py])` ממירות בין קואורדינטות נתונים לנקודות קנבס.
- הגדירו `x_log_base` או `y_log_base` לצירים לוגריתמיים (טווחים חיוביים), ו-`edge_axes=true` ב-`Plot` כדי למקם סרגלים לאורך השוליים השמאלי והתחתון.

## סריגים ונתיבים מתעוותים

`ax.deform_grid(f)` ו-`ax.deform_path(f, points=..., closed=true)` מעוותות קווי
סריג או קווים שבורים לפי `f([x, y]) -> [x2, y2]` כאשר `progress` נע מ-`0` אל `1`
(הגדילו `samples=32` לעיקולים חדים יותר):

```ebi-scene
../scenes/deform.ebi
```

## השוואת עקבות מרובות

`ax.plot_line_collection(lines, colors=..., y_offset=...)` מציירת מספר עקבות
`[x, y]` עם הפרדה אנכית אופציונלית. `ax.scatter` מקבלת רשימות `colors` ו-`radii`
לכל נקודה (או ערך יחיד ל-`fill` ו-`radius`):

```ebi-scene
../scenes/dense.ebi
```

## הנפשת הנתונים

העבירו סיגנלים אל `points`, `level`, `dx`, `x` או `bandwidth` (תוך שמירה על
ערכים שלמים עבור מונים כמו `bins` ו-`samples`), או קשרו
`sig ax = Axes(x_range=[-extent, extent])` כדי לבצע זום בצירים ובסדרות יחד.
עבור פונקציות נדגמות, העבירו `parameter=value` כדי להעביר ארגומנט `Number` חי
בסוף רשימת הפרמטרים של פונקציית הקריאה החוזרת:

```ebi-scene
../scenes/live_contour.ebi
```
