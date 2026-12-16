# משתנים

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```

שנו את ערך היעד של `level` כדי לראות את העיגול מתרחב, את המלבן מסתובב ואת
מד ההתקדמות מתעדכן יחד איתם.

## קישורים ותגובתיות

ל־Ebi יש שלוש צורות קישור:

- `let` לוכד תמונת מצב בלתי ניתנת לשינוי של הערך כפי שהוא ברגע ההגדרה.
- `mut` יוצר קלט בר־שינוי שאפשר להציב לו ערך מחדש או להניע באמצעות `animate(...)`.
- `sig` מגדיר אות תגובתי הנגזר מקלטים אחרים ומתעדכן אוטומטית בכל פעם שקלטים
  אלה משתנים.

שמות תקניים מוגנים, והסתרת (shadowing) קישור מתחום עוטף היא שגיאה.

מאפיינים של אלמנטים שומרים ביטויים חיים. השתמשו ב־`let saved = level` כשאתם
זקוקים לתמונת מצב במקום לתלות חיה. ביטויי אות חייבים להיות טהורים, ושתי
אנימציות אינן יכולות לכתוב לאותו קלט `mut` בו־זמנית.

להעברה והחזרה של אותות חיים בפונקציות, ראו
[פרמטרים וערכי החזרה מסוג אות](functions.md#signal-parameters-and-returns).
לאנימציית אותות באמצעות פריימי מפתח, ראו [עקומות](types/curves.md).

## קלטים משוקפים

`reflect(default, key=..., label=...)` חושף קלט זמן־ריצה בעל טיפוס בתחום
המודול כך שאפשר לכוונן ערכים במפקח של Shrimply, במגרש המשחקים בדפדפן או
ב[שורת הפקודה](cli.md#reflected-input-overrides):

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```

שנו את הכותרת, את צבע ההדגשה או את האטימות למעלה כדי לראות את הרשומה מתעדכנת.
לחיצה על **איפוס** משחזרת את ערכי ברירת המחדל.

### טיפוסים מספריים וטיפוסי יחידות חסומים

`Percent<0%, 100%, 5%>` מגדיר מינימום כולל, מקסימום כולל וגודל צעד בפקד המפקח
בסדר הזה. שלושת הארגומנטים משתמשים ביחידה של טיפוס הבסיס — לדוגמה,
`Number<0.25, 3, 0.05>` עבור מהירות ניגון או `Duration<0s, 2s, 50ms>` עבור
השהיה. ערך מפורש כמו `53%` עדיין תקף בתוך הגבולות, ו־Ebi בודק את הגבולות הן
על ערכי ברירת המחדל והן על דריסות.

אפשר לציין כל אחד מהארגומנטים לפי שם כדי להגדיר אותם בנפרד. לדוגמה,
`Length<step=1pt>` משאיר את האורך ללא חסמים ומעניק לפקד המפקח שלו קפיצה של
1 pt. `Length<12pt, step=1pt>` מגדיר גם מינימום. חסמים וקפיצות שהושמטו
משתמשים בהגדרות של טיפוס הבסיס.

### כללי שיקוף

- מפתחות ברירת המחדל הם `relative/file.ebi::variable_name` (בתוספת נתיבי שדות
  מקוננים כגון `style.fill`). הגדירו `key="..."` מפורש כדי שדריסות שמורות
  יישארו יציבות גם לאחר שינוי שמות משתנים; מפתחות כפולים נכשלים.
- הקריאה ל־`reflect` מתבצעת פעם אחת ברמת המודול. בהצהרת `sig` היא צריכה להופיע לבדה מימין לסימן השוויון. את החישובים יש לבצע באות נפרד.

### שיתוף ערכים בין קליפים

עם `let`, הקריאה ל־`reflect` יוצרת קבוע שניתן לערוך. עם `sig` אפשר גם לחבר מקור. כדי לשתף ערך מוסיפים `export` להצהרה ברמת המודול.

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

בחלונית **Signals** בוחרים מקור מתאים מאותו רצף. חיבורים שיוצרים מעגל אינם מופיעים ברשימה. בחירה ב־**Local** משחזרת את הערך המקומי.
