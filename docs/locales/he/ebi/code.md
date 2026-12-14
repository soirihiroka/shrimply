# קוד

```ebi-demo-open
type PreviewEdit = "type" | "morph"
let effect: PreviewEdit = "type"
let pattern = r"0[0-9]"
let replacement = "04"
mut row = 1
mut column = 1
mut cursor_shape: "block" | "bar" = "block"
sig cursors: List<TextCursor> = [TextCursor(row, column, shape=cursor_shape)]
fn highlight(radius: Length): CodeTheme {
    return CodeTheme(selection=Color("#3584e470"), inactive_opacity=0.65, selection_radius=radius)
}

let view = <Code lang="python" width={84%} h-134 font_size={13pt} line_height={18pt}
    theme={highlight(0pt)} cursors={cursors} line_numbers={true} scope_indicators={true}
    position={[0pt, -14pt]} x_align={Align.Center} y_align={Align.Center}>
    def summarize(items):
        total = sum(items)
        return f"{total:02}"

    def report(items):
        label = summarize(items)
        return f"Total: {label}"
</Code>
let command_hint = <Text font={Font(["monospace"])} font_size={14pt} fill="blue2"
    position={[0pt, 81pt]} x_align={Align.Center} y_align={Align.Center}>NORMAL</Text>
view
command_hint
wait(450ms)
command_hint.edit("3Gf0v")
row = 3
column = 21
view.range(regex="0", within=view.range(name="summarize")).select(duration=250ms, ease="smooth")
wait(350ms)
command_hint.edit("l")
column = 22
view.range(regex=pattern).select(duration=250ms, ease="smooth")
view.style(theme=highlight(2pt), duration=500ms, ease="smooth")
wait(400ms)
command_hint.edit("<Esc>")
view.select(duration=200ms)
command_hint.edit(":%s/" + pattern + "/" + replacement + "/")
view.range(regex=pattern).select(duration=250ms, ease="smooth")
wait(650ms)
cursor_shape = "bar"
view.range(regex=pattern).edit(code=replacement, duration=750ms, animation=effect)
wait(400ms)
cursor_shape = "block"
command_hint.edit("ggzc")
row = 1
column = 1
view.range(name="summarize").fold(duration=150ms, ease="smooth")
wait(650ms)
command_hint.edit("zo")
view.range(name="summarize").unfold(duration=150ms, ease="smooth")
wait(900ms)
```

התצוגה המקדימה עוקבת אחר רצף עריכה של Vim. `v` מתחיל בחירה לפי תווים,
`l` מרחיב אותה, `:%s` מחליף את התאמת הביטוי הרגולרי, ו־`zc` ו־`zo` סוגרים
ופותחים את הקיפול של `summarize`. שנו את `replacement` או נסו `effect = "morph"` בקוד המקור.

העניקו לקוד מוטמע מאפיין `lang` והעבירו אותו באמצעות `code={source}` או כגוף
XML מילולי. השתמשו ב־`src="file.py"` כדי לטעון קובץ באופן יחסי לקובץ הסצנה.
ממדים קבועים מאפשרים לכם [לגלול](elements/box.md#scrolling) או [לגלוש שורות ארוכות](elements/text.md).

ברירת המחדל של `Code` היא גופן ברוחב קבוע (monospace). ברירת המחדל של `Text` היא sans-serif.

שניהם מקבלים רשימה של סמנים (`cursors`). מספור השורות והעמודות מתחיל מ־1.
סמן `"bar"` מסמן נקודת הכנסה. סמן `"block"` מכסה כברירת מחדל את התו הבא.
הגדירו `color`, `width` או `radius` כדי להתאים אישית כל אחת מהצורות.

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## טלאי ועריכה

`CodeStyle`, `CodeTheme` ו־`CodeSpan` מציינים את הרשומות המוחזרות מהבנאים
שלהם בעלי אותו השם. ברירת המחדל למשך של `Text.edit` ו־`Code.edit` היא `0s`.
ברירת המחדל לקיפול ופתיחה היא `100ms`. מתודות מתוזמנות אחרות משתמשות בברירת
מחדל של `300ms`. הגדירו `ease` כדי לשנות את קצב התאוצה של עריכה מתוזמנת.
ברירת המחדל היא `"spring"`.

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

השתמשו ב־`edit(text, font=...)` על `Text` או `Code` כדי להחליף את התוכן שלהם
על ציר הזמן. השתמשו ב־`edit(font=...)` כדי לשנות את הגופן ולשמור על הטקסט
הנוכחי. עבור טקסט המונע על־ידי אות, קשרו את הגופן לאות כדי לשנות אותו לאורך
זמן. `Code` מדגיש את תחביר הטקסט המוחלף בשפה הנוכחית שלו. השתמשו
ב־`selection.edit(code=...)` כדי להחליף טווח בקוד המקור, או העבירו מחרוזת
diff מאוחד אל `code.patch(patch=...)`. כל אחת מהמתודות מקבלת קובץ החלפה או
טלאי באמצעות `src=...` במקום תוכן מוטמע. ציינו `file` כאשר ה־diff מכיל שינויים
עבור מספר קבצים.

* `type` שומר על הקידומת המשותפת של מקטע שהשתנה, מוחק לאחור עד ההבדל הראשון, ואז מקליד את ההחלפה.
* `morph` מזיז טקסט שנשאר ומעמעם תווים שנכנסים או יוצאים.

`EditAnimation` הוא `"type" | "morph"`. מתודות מתוזמנות מקבלות `Easing` כגון `"linear"` או `"smooth"`.

## בחירת טווח

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` דורשת בורר (selector) והתאמה יחידה. `ranges` מחזירה את כל ההתאמות,
ויכולה להיות ריקה; `occurrence` זמין רק ב־`range`.

| בורר | משמעות |
| --- | --- |
| `name="WorkQueue.push"` | שם הצהרה מסויג; גם שם חשוף יחיד עובד. |
| `level=2` | עומק תחבירי. |
| `line=24, end_line=28` | טווח שורות בקוד המקור. |
| `line=24, column=8, length=5` | טקסט בתוך שורת מקור. |
| `character=120, length=8` | טקסט בהיסט תווים גלובלי. |
| `regex="return [0-9]+", occurrence=2` | התאמת ביטוי רגולרי; השתמשו במחרוזות גולמיות (`r"..."`) עבור סוגריים מסולסלים בביטוי רגולרי. |
| `within=code.range(name="WorkQueue")` | הגבלת בורר אחר לתוך טווח זה. |

מספור השורות, העמודות, התווים והמופעים מתחיל מ־1. הבורר `end_line` כולל את
השורה המצוינת; נקודות הסיום של `CodeRange` שמוחזר אינן כוללות (exclusive).
טווחים קשורים שייכים לתצוגה ולגרסה אחת. בצעו שאילתה מחדש לאחר טלאי; שרשראות
מוטמעות נפתרות בעת מיקום האנימציה שלהן.

## קיפול ועיצוב

```ebi-demo-open
let alternate: "fade" | "morph" = "fade"
let view = <Code lang="python" width={86%} h-114 font_size={12pt}
    line_numbers={true} scope_indicators={true}
    x_align={Align.Center} y_align={Align.Center}>
    def total(x, y):
        result = x + y
        return result

    print(total(2, 3))
</Code>
let scope = view.range(name="total")
view
wait(500ms)
scope.fold(duration=300ms, ease="linear")
wait(400ms)
scope.unfold(duration=300ms, ease="linear")
wait(500ms)
scope.fold(animation=alternate, duration=300ms, ease="linear")
wait(400ms)
scope.unfold(animation=alternate, duration=300ms, ease="linear")
wait(500ms)
```

הקיפול והפתיחה הראשונים משתמשים ב־`"collapse"` ו־`"expand"` כברירת מחדל.
הגובה הנראה של הגוף משתנה תוך כדי תזוזת השורות שמתחתיו. הזוג השני משתמש
ב־`"fade"` כדי לבצע מעבר עמעום צולב בין הפריסות. נסו `alternate = "morph"`
כדי להזיז טקסט שנשאר ולעמעם את החלקים שהשתנו.

```ebi-signature
selection.fold(animation: "collapse" | "morph" | "fade" = "collapse"): Animation
selection.unfold(animation: "expand" | "morph" | "fade" = "expand"): Animation
selection.select(): Animation
selection.scroll_to(align: "nearest" | "start" | "center" | "end" = "nearest"): Animation
selection.style(style: CodeStyle): Animation
code.select(ranges?: List<CodeRange>): Animation
code.style(spans?: List<CodeSpan>, theme?: CodeTheme,
           line_numbers?: Bool, scope_indicators?: Bool): Animation
```

קיפולים משפיעים על תחום אחד באופן בלתי תלוי. בחירה לפי שורה או ביטוי רגולרי
בוחרת את התחום המכיל הפנימי ביותר שלה. אותן אפשרויות אנימציה פועלות גם עם
`code.fold(range=selection)` ו־`code.unfold(range=selection)`.

`CodeStyle` מקבל fill, background, opacity, bold, italic, underline ו־strike;
`CodeTheme` מחיל כללי לכידה בעלי שם, ו־`CodeSpan` דורס טווחי מקור מפורשים.
טווחי span מאוחרים יותר גוברים. `code.select()` מנקה את הבחירה;
`code.style(spans=[])` מנקה דריסות span.

הגדירו `selection` ב־`CodeTheme` כדי לשלוט בצבע ההדגשה ובאלפא שלה, ואת
`selection_radius` כדי לשלוט ברדיוס הפינות שלה. השתמשו
ב־`code.style(theme=..., duration=...)` כדי להנפיש כל אחד מהשינויים בזמן
שטווח נבחר. הגדירו `inactive_opacity=1` כדי להשאיר את הקוד שמסביב באטימות מלאה.

מספרי שורות ומחווני תחום מוסתרים כברירת מחדל. הנפישו אותם באמצעות
`code.style(line_numbers=true, scope_indicators=true)`. חצי התחום מסתובבים יחד
עם הקיפול. מאפיין בבעלות אות חייב להשתנות דרך הקלט שלו, ולא דרך כותב סגנון
או טלאי שני.

שפות מובנות: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON,
Bash, TOML, YAML, SQL וטקסט רגיל. קוד שגוי המוצג בתצוגה נשאר גלוי יחד עם
אבחון תחבירי.
