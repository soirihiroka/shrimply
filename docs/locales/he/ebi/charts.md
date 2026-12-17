# תרשימים

בנו מערכות קואורדינטות באמצעות `Axes()` או `NumberPlane()`, ולאחר מכן עגנו
עקומות, תרשימי פיזור, התפלגויות, מפות חום או משטחים תלת-ממדיים כאלמנטים של Ebi.

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
let amplitude = reflect(1)
fn wave(x: Number, phase: Number): Number {
    return amplitude * sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
animate(phase, to=TAU, duration=3s, ease="linear")
```

בטווחים מהצורה `[min, max, step]`, הפרמטר `step` קובע את מרווח השנתות על הצירים
ואת מרווח הדגימה של פונקציות משורטטות. `x_length` ו-`y_length` מקבלים אורכים
כגון `320pt`.

## סקאלות משותפות, קטגוריות ותאריכים

שתפו מופעים של `LinearScale`, `CategoryScale` או `DateTimeScale` בין פאנלים כך
שהערכים יתיישרו, באמצעות `Grid(spans=...)` ו-`Axis` משותף:

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)` ממירה מחרוזות של קטגוריות או חותמות זמן
  לקואורדינטות נתונים מספריות; `scale_value(scale, value)` ממפה ערכי נתונים
  למיקומי נקודות.
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` ממרכזת
  קטגוריות ברצועות שוות המתחילות ב-`0`.
- `DateTimeScale` מקבלת תאריכי `YYYY-MM-DD` או חותמות זמן בתקן RFC 3339 ב-UTC;
  עצבו את השנתות ב-`Axis` באמצעות `format="%Y-%m-%d"` או `"%H:%M:%S%.3f"`.

## מפות חום וקווי מתאר

`Heatmap`, `ContourPlot`, `Histogram2D` ו-`Hexbin` ממפים נתונים דו-ממדיים דרך
`ColorScale` (`palette`: `"viridis"`, `"plasma"`, `"inferno"`, `"magma"`,
`"turbo"`, `"coolwarm"` או `"gray"`; `normalization`: `"linear"` או `"log"`)
ו-`ColorBar` אופציונלי (`color_value(scale, value)` דוגמת צבע ישירות):

```ebi-scene
scenes/heatmap.ebi
```

| תרשים | נתוני קלט |
| --- | --- |
| `Heatmap` | מטריצה מלבנית של שורות מספריות (ערך אחד לכל תא). |
| `ContourPlot` | סריג דגימה בגודל 2×2 ומעלה עם ערכי `levels` עולים (`filled=true` מצליל רצועות). |
| `Histogram2D` | רשומות `{x, y}` המחולקות לתאים לפי `bins=[columns, rows]`. |
| `Hexbin` | רשומות `{x, y}` המחולקות על פני שני סריגי משושים מוסטים. |

## מדריכי תרשימים

- <span id="plot-functions-data-and-annotations"></span>[פונקציות ונתונים](charts/functions-and-data.md): צירים דו-ממדיים, עקומות, סריגים מתעוותים, תרשימים מרובי עקבות וסיגנלים חיים.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[התפלגויות וסדרות](charts/distributions.md): היסטוגרמות, אומדני צפיפות, תרשימי קופסה/כינור ותרשימים מרובי סדרות.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[תרשימים תלת-ממדיים ושדות](charts/3d-plots.md): `ThreeDAxes`, משטחים, קווי זרימה ושדות וקטוריים.
