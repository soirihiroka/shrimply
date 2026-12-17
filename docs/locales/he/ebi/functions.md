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
להישמר ברשומות או ברשימות, או לעבור אל [הצללות GPU](graphics/shaders.md).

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
