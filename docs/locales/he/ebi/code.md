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


העבירו קוד מוטמע כגוף XML מילולי או באמצעות `code={source}` עם `lang="..."`, או טענו קובץ יחסי לסצנה עם `src="file.py"`. ממדים קבועים מאפשרים [לגלול](layout.md#overflow-and-scrolling) או [לגלוש שורות ארוכות](layout/text.md#wrapping-and-whitespace); ראו [טקסט וגופנים](layout/text.md#text-editing-and-cursors) לאפשרויות `TextCursor`.

שפות מובנות: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON, Bash, TOML, YAML, SQL וטקסט רגיל.

## טלאי ועריכה

```ebi-signature
code.edit(text?: String, font?: Font, animation: "morph" | "type" = "morph"): Animation
code.patch(patch?: String, src?: String, animation: "morph" | "type" = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: "morph" | "type" = "morph",
               file?: String): Animation
```

- החליפו את הבלוק כולו (`code.edit`), טווח נבחר (`selection.edit`), או החילו diff אחיד (`code.patch`, עם `src="..."` לקריאה מהדיסק ו־`file="..."` עבור קובצי diff מרובי קבצים).
- `"type"` מוחק אחורה עד להבדל הראשון ומקליד את התחליף; `"morph"` מזיז אסימונים שנשארו ומעמעם בהצלבה טקסט שנוסף או הוסר.
- משך ברירת המחדל של `edit` הוא `0s`; משך ברירת המחדל של `patch` הוא `300ms` עם `ease="spring"`.

## בחירת טווח

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` דורש התאמה יחידה (`occurrence` מסיר עמימות); `ranges` מחזיר את כל ההתאמות. שורות, עמודות, תווים והופעות מתחילים מ־1 (`end_line` כולל). בצעו שאילתה חוזרת על טווחים לאחר החלת `patch`.

| בורר | התאמות |
| --- | --- |
| `name="WorkQueue.push"` | הצהרה לפי שם מלא או שם פשוט ייחודי. |
| `level=2` | עומק בעץ התחביר. |
| `line=24, end_line=28` | טווח שורות כולל. |
| `line=24, column=8, length=5` | מקטע בתוך שורה. |
| `character=120, length=8` | היסט תווים גלובלי ואורך. |
| `regex=r"return [0-9]+", occurrence=2` | התאמת ביטוי רגולרי. |
| `within=code.range(name="WorkQueue")` | מגביל בורר אחר לטווח חיצוני. |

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

- משך ברירת המחדל של `fold` ו־`unfold` הוא `100ms` (מתמקד בתחום הפנימי ביותר המכיל את `selection`).
- `CodeStyle` מגדיר `fill`, `background`, `opacity`, `bold`, `italic`, `underline` ו־`strike`; `CodeTheme` מגדיר כללי לכידה, צבע `selection`, `selection_radius` ו־`inactive_opacity`; `CodeSpan` עוקף טווחים מפורשים.
- `code.select()` מנקה הדגשות; `code.style(spans=[])` מנקה עקיפות מקטעים.
