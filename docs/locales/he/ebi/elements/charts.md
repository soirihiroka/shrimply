# תרשימים

התחילו עם `Axes()` עבור גרף או `NumberPlane()` עבור סריג. אותן קואורדינטות
ממקמות עקומות, סמנים, קווי עזר ותוויות. רכיבים חזותיים אלו הם אלמנטים של
Ebi שניתן למקם ולהנפיש.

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

שנו את **Amplitude** כדי לראות את העקומה ואת הסמן נעים יחד. שניהם גוזרים
את הקואורדינטות שלהם מאותו אות. הזזת ה-`Plot` מזיזה את הצירים שלו ואת כל
ילדיו יחד. ניתן גם להציב ולהנפיש כל סדרה כאלמנט עצמאי. גרף משתמש בטווח של
ציר ה-x אלא אם מספקים לו `x_range` נפרד. עבור צירים, ערך טווח שלישי הוא צעד
השנתות. בטווח הדגימה של גרף הוא שולט בצעד הדגימה. אורכי Ebi כגון `320pt`
קובעים את `x_length` ו-`y_length`.

## מדריכי תרשימים

- <span id="plot-functions-data-and-annotations"></span>[פונקציות ונתונים](charts/functions-and-data.md) מכסה צירים, עקומות, נקודות והערות.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[התפלגויות](charts/distributions.md) מכסה היסטוגרמות, אמידות צפיפות ותרשימים סטטיסטיים.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[תרשימים תלת-ממדיים](charts/3d-plots.md) מכסה מסלולים תלת-ממדיים, משטחים, שדות זרימה ושדות וקטוריים.
