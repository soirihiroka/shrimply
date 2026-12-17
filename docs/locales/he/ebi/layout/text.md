# טקסט

`Text` מציג טיפוגרפיה רב־שורתית מעוצבת המשתתפת ב[פריסת Box](../layout.md) ותומכת בעריכות תוכן מונפשות, החלפת גופנים וסמנים גלויים.

```ebi-demo-open
let sample = """
First   line.
Second line with several words.
AnExtraordinarilyLongWord
""".trim()

mut mode: "normal" | "pre-wrap" | "nowrap" | "pre-line" = "normal"
mut breaking: "normal" | "anywhere" = "normal"
mut panel_width = 300pt
let heading = <Text font_size={20pt} fill="blue2" position={[0pt,-90pt]}>{mode} · {breaking}</Text>
let panel = <Box width={panel_width} height={145pt} p-16 rounded-lg bg-card_bg_dark
    white_space={mode} overflow_wrap={breaking} overflow-x-hidden
    x_align={Align.Center} y_align={Align.Center}>
    <Text font_size={18pt} text={sample} />
</Box>
panel
heading

let resize = <Animation flow="sequence">
    {animate(panel_width, to=185pt, duration=1.4s, ease="smootherstep")}
    {animate(panel_width, to=300pt, duration=1.4s, ease="smootherstep")}
</Animation>

<Animation>
    {resize.repeat(3)}
    <Animation flow="sequence">
        {wait(800ms)}
        {animate(mode, to="pre-wrap", duration=0s)}
        {wait(1.6s)}
        {animate(breaking, to="anywhere", duration=0s)}
        {wait(1.2s)}
        {animate(mode, to="nowrap", duration=0s)}
        {wait(1.3s)}
        {animate(mode, to="pre-line", duration=0s)}
        {wait(1.5s)}
        {animate(mode, to="normal", duration=0s)}
        {animate(breaking, to="normal", duration=0s)}
    </Animation>
</Animation>
```


## גלישת שורות ורווחים

ברירת המחדל של `Text` היא `whitespace-normal` (בעוד שברירת המחדל של [קוד](../code.md) היא `whitespace-pre`). החילו מאפיין עזר ישירות על `Text`, ירשו אותו מ־`Box` עוטף, או קשרו את `white_space={mode}` להחלפה דינמית:

| מאפיין עזר | רווחים וטאבים | מעברי שורה מפורשים | גלישה בקצה התיבה |
| --- | --- | --- | --- |
| `whitespace-normal` | צמצום | צמצום | כן |
| `whitespace-pre-wrap` | שמירה | שמירה | כן |
| `whitespace-pre-line` | צמצום | שמירה | כן |
| `whitespace-nowrap` | צמצום | צמצום | לא |
| `whitespace-pre` | שמירה | שמירה | לא |

הוסיפו `wrap-anywhere` או `wrap-break-word` (`overflow_wrap`) לשבירת מחרוזות ארוכות החורגות מרוחב קבוע, ו־`overflow-x-hidden` לחיתוך חריגה אופקית.

## גופנים ומשקלים

- `Font(["Bricolage Grotesque", "sans-serif"])` מגדיר רשימת חלופות מסודרת של גופנים מותקנים, מובנים או מרוחקים מ־Google Fonts, או נתיב יחסי לקובץ גופן. ברירת המחדל של `Text` היא `Font(["sans-serif"])`; ברירת המחדל של [קוד](../code.md) היא `Font(["monospace"])`.
- הגדירו `font_size={24pt}` (או `text-sm`, `text-base`, `text-lg`, `text-xl`, `title`) ו־`font_weight={650}` (`1` עד `1000`, ברירת מחדל `400`; גופנים משתנים מבצעים אינטרפולציה חלקה של משקלי ביניים).
- הגדירו `fill="light1"`, `text-blue2` או [הדרגת צבע ליניארית](../graphics.md#linear-gradients).

## עריכת טקסט וסמנים

השתמשו ב־`.edit(...)` כדי להחליף מחרוזת או `Font` של רכיב `Text` על ציר הזמן, וצרפו ערכי `TextCursor` כדי להציג סמן אחד או יותר במיקומי `(row, column)` המתחילים מ־1:

```ebi-demo-open
let line = <Text font_size={28pt} font_weight={650} fill="light1"
    x_align={Align.Center} y_align={Align.Center}>Draft cut</Text>
line
wait(450ms)
line.edit("Draft timeline", animation="type", duration=650ms)
wait(450ms)
line.edit("Final timeline", animation="morph", duration=650ms)
wait(500ms)
```

```ebi-signature
text.edit(
    text?: String,
    font?: Font,
    animation: "morph" | "type" = "morph",
    duration: Duration = 0s,
    ease: Easing = "spring"
): Animation

TextCursor(
    row: Number,
    column: Number,
    shape: "bar" | "block" = "bar",
    color?: Color,
    width?: Length,
    radius?: Length
): TextCursor
```

- `"type"` שומר על הקידומת המשותפת, מוחק אחורה עד להבדל הראשון ומקליד את התווים החדשים.
- `"morph"` מזיז תווים שנותרו למיקומם החדש תוך עמעום הדרגתי של תווים שנוספו ושנמחקו.
- קראו ל־`line.edit(font=new_font)` ללא `text` להחלפת גופן במקום (או קשרו `font={sig_font}` כשהטקסט עצמו מונע על ידי סיגנל).
- העבירו `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]` על `Text` או [קוד](../code.md) (`"bar"` מסמן נקודת הכנסה; `"block"` מכסה את תא התו).
