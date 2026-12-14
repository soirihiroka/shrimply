# פונקציות

הגדירו לפונקציה פרמטרים בעלי טיפוס וטיפוס החזרה, ואז קראו לה לפי שם או
באמצעות [תחביר תגיות XML](syntax.md#xml-tag-syntax).

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

פונקציות גנריות תומכות בערכי ברירת מחדל לפרמטרי טיפוס (`<T = Data>`)
ובאילוצים (`<T: Numeric>`). העבירו ארגומנטי טיפוס לפי סדר ההכרזה או לפי שם,
כמו ב־`choose<Right = String>(...)`. ארגומנטים מיקומיים קודמים לארגומנטים
בעלי שם. ארגומנט טיפוס שתשמיטו עדיין יכול להיות מוסק או להשתמש בברירת המחדל
המוצהרת שלו. גם כינויי טיפוס גנריים מקבלים ארגומנטים בעלי שם.

## פונקציות טהורות ויכולות

פונקציות הן טהורות כברירת מחדל: הן יכולות לקרוא את הארגומנטים שלהן, ערכי
`let` חיצוניים בלתי ניתנים לשינוי ופונקציות עזר טהורות, והן יכולות לשנות
משתני עזר מקומיים. קריאה או כתיבה של מצב חיצוני, קבלת אותות חיים או ביצוע
קריאות חיצוניות דורשות הצהרה מפורשת של יכולות על ההכרזה:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` מתיר פרמטרים ברי־שינוי וכתיבות נצפות.
- `sig` מתיר פרמטרים מסוג אות חי והחזרת אותות.
- `ref` מתיר קריאה של מצב חיצוני בר־שינוי או מסוג אות, או קריאה ממשאבים חיצוניים.

יכולות הן חלק מהטיפוס של הפונקציה (כגון `fn (value: Number): Number` או
`fn<ref> (): Number`), והקורא חייב להתיר כל יכולת הנדרשת על־ידי הפונקציות
שאליהן הוא קורא. הבדיקה הבוליאנית `assert(condition, message=...)` ושאילתות
נתונים לקריאה בלבד הן טהורות.

## פרמטרים וערכי החזרה מסוג אות

פרמטר רגיל דוגם את הערך הנוכחי בזמן הקריאה. סמנו פרמטר וטיפוס החזרה ב־`sig`
(והעניקו לפונקציה את היכולת `<sig>`) כדי לשמור על הערכים חיים:

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

פרמטר `sig` מקבל גם קבועים. כתבו `: sig List<Number>` כדי להחזיר רשימה חיה.

## פונקציות אנונימיות

פונקציות אנונימיות משתמשות באותו תחביר של פרמטרים בעלי טיפוס וטיפוס החזרה
ולוכדות קישורים לקסיקליים:

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## החלה חלקית

ספקו ארגומנט אחד או יותר לפי שם לפונקציה בעלת פסוקית יחידה תוך השארת לפחות
ארגומנט חובה אחד פתוח, כדי ליצור פונקציה חדשה עבור הפרמטרים הנותרים. Ebi
בודק מיד את הטיפוסים של הארגומנטים הקשורים. ברגע שכל ארגומנטי החובה מסופקים,
Ebi קורא לפונקציה וממלא פרמטרים אופציונליים שהושמטו בערכי ברירת המחדל שלהם.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

ארגומנטים קשורים רגילים נדגמים בעת יצירת הפונקציה החלקית, בעוד פרמטרי `sig`
קשורים נשארים חיים. פונקציות חלקיות יכולות לעבור כארגומנטים, לחזור מפונקציה,
להישמר ברשומות או ברשימות, או לעבור אל [פונקציות GPU](#gpu-functions).

## פסוקיות פונקציה מותנות

פונקציה יכולה להכריז על מספר פסוקיות זרות הנבחרות לפי מחרוזות קבועות או
עידונים מספריים:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` הוא עידון לשלמים של `Number`. השוואות דורשות יחידות תואמות (כגון
`Duration <= 1s`). תחומי הפסוקיות חייבים להיות זרים באופן ניתן להוכחה —
פסוקיות חופפות הן שגיאת קומפילציה ואינן נפתרות לפי סדר הופעתן בקוד.

## תיעוד פונקציות

הניחו שורות הערה רצופות של `#` או `##` ישירות מעל הצהרת פונקציה כדי לתעד
אותה. שרת השפה מרנדר את סיכום ה־Markdown בריחוף, בהשלמה ובעזרת חתימה.
השתמשו ב־`@param` לפרמטרים, ב־`@returns` לתוצאה וב־`@example` לדוגמאות:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

כתבו הערות תיעוד נפרדות מעל פסוקיות עומס־יתר (overload) כדי לתאר כל פסוקית.

## פונקציות GPU

פונקציית Ebi המקבלת `ctx: ShaderContext` ומחזירה `Color` יכולה לרוץ על
ה־GPU לכל טקסל דרך `ShaderTexture` או `Material.shader`. השתמשו
ב[החלה חלקית](#partial-application) כדי לקשור uniforms ופרמטרי `sig` חיים
לפי שם:

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = plasma_shader)}/>
    </Box>
</Box>
animate(progress, to = 1, duration = 6s, ease = "linear")
```

### `ShaderContext` ותת־הקבוצה הנתמכת

- `ctx.u`, `ctx.v` ו־`ctx.uv` מחזירים קואורדינטות מנורמלות מהפינה השמאלית העליונה.
- `ctx.resolution` מחזיר את גודל הטקסטורה בפיקסלים, `ctx.aspect` הוא הרוחב
  חלקי הגובה, ו־`ctx.dpi` מחזיר את ה־DPI של שדה התצוגה.
- ארגומנטים קשורים נשארים מבוקרי־טיפוסים; פרמטרי `sig` קשורים נדגמים בכל
  פריים ומעדכנים את טקסטורת ה־GPU אוטומטית.
- השמיטו את `size` ב־`ShaderTexture` כדי להתאים לממדי הפיקסלים של מסגרת
  ה־`Image`, או העבירו `size` עבור [טקסטורה](types/textures.md) ברזולוציה קבועה.
- טיפוסי קלט קשורים נתמכים: `Number` חסר יחידות, `Bool`, `Color` ורשימות
  מספריות בגודל קבוע.
- מבני גוף נתמכים: אריתמטיקה, השוואות, `let`, `if`, `return`, אינדוקס קבוע
  ברשימה, `Rgb`, ליטרל `Color`, קריאת ערוצי RGB, פונקציות מתמטיות נתמכות
  וקריאות ישירות לפונקציות עזר טהורות. הערכת GPU משתמשת במספרים עשרוניים
  של 32 ביט; החזירו ערוצי צבע מנורמלים וסופיים.

### מתמטיקה ב־CPU וב־GPU

קוד Ebi רגיל ושיידרים של טקסטורות, חומרים, קודקודים ופרגמנטים חולקים פעולות
סקלריות ווקטוריות. פעולות סקלריות כוללות `fract`, `lerp`, `smoothstep`,
`clamp` וטריגונומטריה. פעולות וקטוריות כוללות `dot`, `norm`, `normalize`
ו־`cross`. השתמשו ברשימות באורך קבוע של שניים עד ארבעה מספרים עבור וקטורי
שיידר ובשלושה מספרים עבור `cross`. נרמול של וקטור אפס מחזיר אפס.

שתי פונקציות רעש הגרדיאנט מקבלות `List<Number, 2>` דו־איברית ומחזירות
`[value, dx, dy]`, כאשר `dx` ו־`dy` הן הנגזרות החלקיות האנליטיות ביחס
לקואורדינטות הקלט. השתמשו בהן בקוד Ebi רגיל ובשיידרים של קודקודים ופרגמנטים
ב־mesh.

| פונקציה | סריג ואינטרפולציה |
| --- | --- |
| `perlin_noise([x, y])` | רעש Perlin משופר עם אינטרפולציה ממעלה חמישית (quintic) על סריג ריבועי. |
| `simplex_noise([x, y])` | רעש גרדיאנט Simplex עם דעיכה רדיאלית על סריג משולשי. |

### ייצוא WGSL

`shader_wgsl(shader = ripple_shader)` מחזירה את קוד המקור של שיידר החישוב
WGSL שנוצר, מבלי להריץ מעבר GPU. מארח WebGPU קושר טקסטורת אחסון RGBA8
ב־group 0 binding 0 ומשגר בקבוצות עבודה של 8×8. Binding 1 הוא חוצץ קריאה־בלבד
ארוז של מספרי 32 ביט נקודה צפה המתחיל ב־DPI ואחריו הארגומנטים הקשורים
בהיסטים הנקובים בקוד המקור שנוצר (`Bool` משתמש ב־0/1; `Color` משתמש בערוצי
sRGBA ישרים).
