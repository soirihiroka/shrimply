# טקסט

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

הלוח ממשיך להצטמצם ולהתרחב בזמן שכללי גלישת השורות משתנים. שימו לב לרווחים אחרי *First*, למעבר השורה לפני *Second*, ולמקום שבו המילה הארוכה נשברת.

מירכאות משולשות שומרות על מעברי שורה ורווחים. קראו ל-`.trim()` כדי להסיר תווים לבנים משני קצות המחרוזת. השתמשו ב-`r"""` כאשר ברצונכם שסוגריים מסולסלים יטופלו כטקסט מילולי.

## בחירת כלל גלישת שורות

`Text` מתחיל עם `whitespace-normal`. החילו מאפיין עזר על הטקסט או על ה-`Box` ההורה שלו, או קשרו את `white_space={mode}` כדי לשנות את הכלל במהלך אנימציה.

| מאפיין עזר | רווחים וטאבים | מעברי שורה מפורשים | גלישה בקצה התיבה |
| --- | --- | --- | --- |
| `whitespace-normal` | צמצום | צמצום | כן |
| `whitespace-pre-wrap` | שמירה | שמירה | כן |
| `whitespace-pre-line` | צמצום | שמירה | כן |
| `whitespace-nowrap` | צמצום | צמצום | לא |
| `whitespace-pre` | שמירה | שמירה | לא |

השתמשו ב-`wrap-anywhere` או ב-`wrap-break-word` כדי לשבור מילה ארוכה שהייתה גולשת מרוחב קבוע. כדי לחתוך את הגלישה, השתמשו ב-`overflow-x-hidden`. ברירת המחדל של [קוד](../code.md) היא `whitespace-pre`, והוא שומר על מספרי שורות המקור כאשר שורה גולשת.

## בחירת גופן

הגדירו `font_size={24pt}` ו-`font={Font(["sans-serif"])}` כדי לבחור משפחת גופנים וגודל.

הגדירו `font_weight={650}` לטקסט מודגש יותר. המשקל נע בין 1 ל-1000 וברירת המחדל היא 400. גופנים משתנים (variable fonts) יכולים להשתמש במשקלים שבין הסגנונות בעלי השם שלהם.
