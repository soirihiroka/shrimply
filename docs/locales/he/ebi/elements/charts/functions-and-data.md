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

התצפיות מופיעות בהדרגה שנה אחת בכל פעם. כל נקודה משדכת בין הטמפרטורה
היומית הנמוכה לגבוהה מתוך 1,461 תצפיות מזג האוויר בסיאטל בין השנים 2012
ל-2015. [נתוני NOAA באמצעות Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

`read<List<WeatherDay>>` מקבל נתיב יחסי לפרויקט או כתובת HTTP(S).
Ebi משתמש בסיומת הנתיב של הכתובת כדי לבחור את פורמט הנתונים. מטמון מוגבל
בזיכרון עושה שימוש חוזר בהורדות בין טעינות חמות (hot reloads). הפעלה מחדש
של ההפעלה מורידה אותם שוב.
בדפדפן, השרת חייב לאפשר בקשות חוצות-מקור (CORS) כאשר הוא נמצא במקור שונה.

| שימוש | לציור |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | צירים קרטזיים, סריג מלבני, קווי עזר קוטביים או מישור מרוכב. קראו ל-`frame()` כדי להציג אותם. |
| `NumberLine`, `UnitInterval` | ציר אופקי יחיד עם תוויות. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | פונקציה, פונקציה המחזירה `[x, y]`, או רדיוס כפונקציה של זווית ברדיאנים. |
| `ax.plot_implicit_curve(f)` | קבוצת רמה כגון `x*x + y*y - 1 = 0`, עם `level=0` כברירת מחדל. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | קו, סמנים או עמודות. כל זוג קואורדינטות הוא `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | שטח עד הציר או עד `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | נגזרת, אינטגרל מנקודת הקצה התחתונה של הטווח, או מיתר (secant) עם שינוי אנכי ואופקי. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | קווי עזר והערות. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | חץ מראשית הצירים, חצים שנדגמו משדה וקטורי, או מסלולים דרך אותו שדה. |

השתמשו ב-`ax.c2p([x, y])` כדי למקם אלמנט של Ebi מתוך נתונים. השתמשו ב-`ax.p2c([x, y])`
לפעולה ההפוכה. עבור ציר לוגריתמי, הגדירו `x_log_base` או `y_log_base` והשתמשו
בקצות טווח חיוביים. במישור מרוכב, העבירו `[real, imaginary]`.

הגדירו `edge_axes=true` על `Plot` כדי למקם את הסרגלים ואת תוויות השנתות לאורך
הקצה השמאלי והתחתון. הסריג מצויר מאחורי הסדרות.

העבירו אות אל `points` ב-`ax.plot_line_graph` או ב-`ax.scatter` כדי להזיז את הנתונים. עבור גרף של פונקציה, העבירו `Number` שני לתוך פונקציית ה-callback באמצעות `parameter=` כמו ב-[דוגמת הגל](../charts.md). עקומות וקווי מתאר דגומים שומרים על הנקודות שחושבו בעת הבנייה. ניתן להנפיש את המיקום, הסיבוב, קנה המידה או האטימות של האלמנט המתקבל.
