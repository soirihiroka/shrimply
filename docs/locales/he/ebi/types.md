# טיפוסי נתונים

הטיפוסים המובנים כוללים את `Number`, `Bool`, `String`, `Color`, יחידות מספריות,
`Fraction`, `Element`, `Font`, `Random`, `Option<T>`, `List<T, N>`, `Array<T>`,
`Dict`, `Data`, `DataFrame`, `Curve`, `Texture`, רשומות, טיפוסי enum ואיחודי
ליטרלים.

ממשקי API מפורטים עבור טיפוסים מורכבים וטיפוסי תחום:

- [אוספים](types/collections.md) — `List<T, N>`, חיתוך (slicing), `Array<T>`, `Dict`, `Counter`, `ChainMap` ו-`OrderedDict`
- [DataFrames ו-SQL](types/dataframes-and-sql.md) — `DataFrame`, `Series` ושאילתות SQL מוקלדות מסוג `query<T>`
- [צבעים](types/colors.md) — מרחבי צבע, ערבוב, התאמות תפיסתיות והמרות
- [עקומות](types/curves.md) — עקומות מבוססות פריימי מפתח ומסלולים גאומטריים
- [טקסטורות](types/textures.md) — יצירת `Texture`, מסננים, מסכות והרכבה

## מספרים, יחידות ומתמטיקה מדויקת

- **אריתמטיקה מדויקת:** מספרים וזמן משתמשים באריתמטיקה רציונלית מבוקרת, כך
  שצירי זמן לעולם אינם צוברים סחיפת נקודה צפה. `Fraction(num, den)` חושף את
  `.numerator` ו-`.denominator`.
- **משכי זמן:** `0.5s`, `250ms`, `7m`, `4m1s`, `1s250ms` (יחידות מורכבות
  בסדר יורד של `m`, `s`, `ms`).
- **פריסה וזוויות:** `pt`, `px` (`96px == 72pt`), `%`, `deg`. אי-התאמה בין
  יחידות נכשלת באופן מפורש.
- **וקטורים ומטריצות:** רשימות `List` מספריות תומכות באריתמטיקה איבר-איבר,
  `dot`, `norm`, `cross` ו-`concat(a, b)`. רשימות מקוננות לפי שורות
  (`List<List<Number, 3>, 2>`) תומכות בכפל מטריצות `*`, `transpose` ו-`inverse`
  (עד 64×64).

### המרות והסבות סקלריות

קריאות לפונקציות מנסות תחילה התאמת טיפוס מדויקת, ולאחר מכן מאפשרות הסבה
סקלרית נתמכת אחת לכל ארגומנט (לדוגמה, העברת `"1.5"` לפרמטר מסוג `Number`).
מחרוזת לא תקינה נכשלת עם שגיאת המרה.

- ערך `Duration` מומר לשניות מדויקות כאשר הוא מועבר לפרמטר מסוג `Number`,
  מוחזר מביטוי מסוג `Number`, או משולב בפעולות חשבון והשוואות כגון
  `2 + 500ms` או `500ms < 1`. הכפלת משך זמן במספר מחזירה `Duration`; חלוקת
  שני משכי זמן מחזירה יחס חסר יחידות.
- ערך `Number` המועבר לפרמטר מסוג `Duration` מפורש כשניות
  (`wait(0.5)` ממתין `500ms`).
- העברת `Number` או `Duration` לפרמטר מסוג `String` מעצבת אותו כמו
  `str(value)` (עיצוב ברירת המחדל למשך זמן משתמש בשניות ובאלפיות השנייה כגון
  `"1s500ms"`, או בשברים מדויקים כגון `"1/3s"`). כאשר שני סעיפים דורשים אותו
  מספר של הסבות, Ebi מעדיף פחות המרות למחרוזת.

בנאים ומפענחים מפורשים:

- `float(value)` — מפענח מחרוזות עשרוניות או מחרוזות משך זמן וממיר משכי זמן
  לשניות.
- `int(value)` — מפענח מחרוזות שלמים או משכי זמן, קוטם מספרים לכיוון האפס,
  וממיר ערכים בוליאניים ל-`0` או ל-`1`.
- `bool(value)` — ממיר מספרים של אפס/שונים מאפס ומחרוזות `"false"`/`"true"`.
- `Duration(value)` — ממיר שניות או מפענח מחרוזות הכוללות יחידות כגון
  `"1s500ms"`.
- `try_int`, `try_float`, `try_bool`, `try_duration` — מחזירים `Option<T>` כאשר
  הפענוח עלול להיכשל.
- `str(value, format=...)` — מעצב כל ערך כטקסט.

## מחרוזות ועיצוב

מחרוזות רגילות משלבות ביטויים ומפרטי עיצוב בסגנון Python ללא קידומת `f`.
מחרוזות גולמיות `r"..."` שומרות על סוגריים מסולסלים כתווים מילוליים תוך
שמירה על רצפי בריחה תקניים (`\n`, `\"`). סוגריים מסולסלים כפולים כותבים
סוגריים מסולסלים מילוליים. מירכאות משולשות (`"""..."""` / `'''...'''`)
שומרות על טקסט רב-שורתי.

```ebi-demo
let num = 42
let binary = "bits={num:08b}"
let fraction = "share={0.125:.1%}"
let literal = r"{this is literal text}"
mut count = 1
sig caption = "count={count}"
count = 2
{binary=binary, fraction=fraction, literal=literal, caption=caption}
```

`str(value, format="08b")` משתמש באותו מנוע עיצוב (`b`, `o`, `x`, `X`, `d`,
`c`, `f`, `F`, `e`, `E`, `g`, `G`, `%`, `conversion="s"|"r"|"a"`, יישור, מילוי,
סימן ודיוק; מפרט אזורי `n` נדחה).

מתודות של מחרוזות פועלות על ערכים סקלריים של Unicode: `len()` (או
`len(text)`), `trim()`, `split(separator)` (מפריד לא ריק, שומר על חלקים ריקים),
`replace(from, to)`, ו-`pad_start` / `pad_end` / `pad_center(width, fill?)`
(מילוי בתו בודד, רווח כברירת מחדל).

## רשומות, טיפוסי enum, אופציות ואיחודים

טיפוסי רשומה הם מבניים וניתנים להרכבה באמצעות `&` ו-`-`:

```ebi
type RunInfo = { run: String, n: Number }
type Measurements = { x: Number, y: Number }
type Sample = RunInfo & Measurements
type Coordinates = Sample - RunInfo
```

- **טיפוסי Enum** תומכים במטענים (payloads) וב-[`match`](syntax.md#match-statements)
  ממצה.
- **`Option<T>`** מייצג ערך אופציונלי (`Some` / `None`). השתמשו ב-
  `option.unwrap(default)` כדי לחלץ ערך או לחזור לערך ברירת מחדל.
- **איחודי ליטרלים של מחרוזות** מגדירים קבוצות סגורות של אפשרויות וניתן לתת
  להם שם באמצעות `type`:

```ebi-demo
type Variant = "before" | "after"
fn select_variant(variant: Variant): Variant { return variant }
select_variant("before")
```

הספרייה התקנית מספקת את `Easing` ו-`EditAnimation`, וניתן להגדיר כינויים צרים
יותר כגון `type AnimationType = "type" | "morph"`.

## ערכים אקראיים

`Random(seed=42)` יוצר מקור אקראי דטרמיניסטי (ברירת המחדל של `seed` היא `0`).
ערכי seed ואינדקסי דגימה הם מספרים שלמים לא-שליליים של 64 סיביות. כל מתודה
מקבלת אינדקס דגימה מפורש, כך שדגימה בכל סדר מפיקה תוצאות זהות:

```ebi-demo
let rng = Random(seed = 42)
let x = rng.number(0, min = -40%, max = 40%)
let count = rng.integer(1, min = 1, max = 5)
let visible = rng.chance(2, probability = 0.75)
let direction = rng.choose(3, [-1, 1])
{x=x, count=count, visible=visible, direction=direction}
```

`number` ו-`integer` כוללים את `min` ואינם כוללים את `max`. ללא גבולות,
`number` דוגם מהטווח `[0, 1)`; העבירו גבולות עם יחידות תואמות כדי לדגום אחוזים,
משכי זמן או זוויות ישירות. `integer` דורש את שני הגבולות, `chance` מקבל
הסתברות בטווח `[0, 1]`, ו-`choose` בוחר פריט אחד מרשימה או ממערך שאינם ריקים.
