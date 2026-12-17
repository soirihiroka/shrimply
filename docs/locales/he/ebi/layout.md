# פריסה

`Box` הוא מכל הפריסה הכללי והמלבן המעוגל של Ebi. הוא מסדר רכיבי בן בזרימת flexbox, חותך וגולל תוכן חורג, וחולק מאפייני עזר של טיפוגרפיה, גלישה וקביעת גודל עם [טקסט וגופנים](layout/text.md), [קוד](code.md) ו[מתמטיקה (TeX)](layout/tex.md).

לגימורי משטח (`Material.*`) ואפקטי פיקסלים על GPU (`Effect`) בתיבות, ראו [חומרים ואפקטים](graphics/materials-and-effects.md). כדי לפרוס פעולות בציר הזמן באמצעות אותו מודל זרימה, ראו [אנימציה](animation.md).

```ebi-demo-open
fn tiles(): List<Element> {
    return [
        <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-purple3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-orange3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-green3/>,
    ]
}

let row_count = 4
let label_height = 15pt
let section_gap = 5pt

fn caption(label: String): Element {
    return <Text text-sm height={label_height} fill="light1">{label}</Text>
}

mut compression = 0
sig row_width = 100% - 42% * compression
sig row_height = 32pt - 6pt * compression
sig column_width = 100% - 18% * compression
sig column_height = row_count * row_height + (row_count - 1) * (label_height + 2 * section_gap)

<Box w-94% h-244 p-10 gap-12 flex-row items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Box w-70% shrink-0 flex-col gap={section_gap}>
        {caption("Fixed gap")}
        <Box width={row_width} height={row_height} p-6 flex-row gap-10 items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space between")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-between items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space around")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-around items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Row growth")}
        <Box width={row_width} height={row_height} p-6 gap-10 flex-row rounded-8 bg-dark3>
            <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>
            <Box basis-48 grow h-full rounded-5 bg-purple3/>
            <Box basis-52 flex_grow={2} h-full rounded-5 bg-orange3/>
            <Box w-26 h-full shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
    <Box grow flex-col gap={section_gap}>
        {caption("Column growth")}
        <Box width={column_width} height={column_height} p-6 gap-6 flex-col items-center rounded-8 bg-dark3>
            <Box w-26 h-18 shrink-0 rounded-5 bg-blue3/>
            <Box w-26 basis-60 grow rounded-5 bg-purple3/>
            <Box w-26 basis-60 flex_grow={2} rounded-5 bg-orange3/>
            <Box w-26 h-18 shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
</Box>

wait(450ms)
animate(compression, to=1, duration=1100ms, ease="smootherstep")
wait(450ms)
animate(compression, to=0, duration=1100ms, ease="smootherstep")
```


## סידור ילדים

`Box` פשוט הוא שקוף, ממלא את הרוחב הזמין ועורם את ילדיו אנכית. הוספת `flex-row` (או `flex`) עוברת לזרימת flex אופקית, ו־`flex-col` עוברת לזרימת flex אנכית. מכל flex ללא רוחב מפורש מתכווץ לפי תוכנו; הוסיפו `w-full` כשהוא צריך להתפרש על מלוא רוחב ההורה.

| מאפיין עזר או תכונה | השפעה |
| --- | --- |
| `flex-row` (`flex`), `flex-col` | כיוון flex אופקי או אנכי (`flex_direction`). |
| `gap-8`, `p-16` | רווח בין ילדים (`gap`) או בתוך התיבה (`padding`). |
| `items-start`, `items-center`, `items-end` | יישור בציר הנגדי (`align={Align.Center}`). |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | פיזור בציר הראשי (`justify={Justify.SpaceBetween}`). |
| `grow`, `grow-0`, `shrink`, `shrink-0`, `basis-80`, `flex-1`, `flex-none` | התרחבות, התכווצות וגודל התחלתי בציר הראשי (`flex_grow`, `flex_shrink`, `flex_basis`). |
| `flex-wrap` | מעביר ילדים לשורות נוספות כשאוזל המקום (`wrap=true`). |

## גודל, יישור ומיקום

```ebi-demo-open
fn tile(width: Length, color: Color): Element {
    return <Box width={width} h-26 shrink-0 rounded-5 fill={color}/>
}

mut wrap_width = 100%

<Box w-94% p-12 gap-7 flex-col items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Text text-sm fill="light1">Fixed, growing, and percentage widths</Text>
    <Box w-full h-42 p-6 gap-6 flex-row rounded-8 bg-dark3>
        <Box w-66 h-full shrink-0 rounded-5 bg-blue4 flex-row items-center justify-center>
            <Text text-sm fill="light1">66pt</Text>
        </Box>
        <Box basis-48 grow h-full rounded-5 bg-purple4 flex-row items-center justify-center>
            <Text text-sm fill="light1">Grow</Text>
        </Box>
        <Box w-28% h-full rounded-5 bg-green5 flex-row items-center justify-center>
            <Text text-sm fill="light1">28%</Text>
        </Box>
    </Box>
    <Text text-sm fill="light1">Wrapping fixed-width tiles</Text>
    <Box width={wrap_width} p-6 gap-6 flex-row flex-wrap rounded-8 bg-dark3>
        {tile(50pt, Color("blue3"))}
        {tile(66pt, Color("purple3"))}
        {tile(42pt, Color("orange3"))}
        {tile(58pt, Color("green3"))}
        {tile(46pt, Color("red3"))}
        {tile(62pt, Color("yellow3"))}
    </Box>
</Box>

wait(600ms)
animate(wrap_width, to=55%, duration=900ms, ease="smootherstep")
wait(600ms)
animate(wrap_width, to=100%, duration=900ms, ease="smootherstep")
```

- `w-240` ו־`h-100` קובעים גדלים בנקודות. `w-full` ו־`h-full` מתרחבים ל־`100%` מתיבת התוכן של ההורה (או הקנבס ברמה העליונה); הוסיפו `shrink-0` בשורת flex כדי למנוע התכווצות. מאפייני אחוזים כגון `w-28%` פועלים גם ישירות על תגים.
- `x_align={Align.Center}` ו־`y_align={Align.End}` מעגנים רכיב בתוך המשבצת שלו, ו־`position={[x, y]}` מזיז אותו באורכים או באחוזים.
- `absolute` (`position_mode="absolute"`) מניח רכיב מעל אחרים מבלי לתפוס מקום בזרימת ההורה (`relative` היא ברירת המחדל).
- קראו ל־`bg(Color("dark5"))` (כולל עם צבע תגובתי `sig`) כדי להגדיר את צבע הרקע של הסצנה; השתמשו ב־`bg(Color("transparent"))` להרכבה שקופה מעל ערוצים תחתונים ב־Shrimply.

## מאפייני עזר לעיצוב

תגי XML מקבלים מאפייני עזר תמציתיים שמתורגמים ישירות לפרמטרים מוקלדים של הרכיב. תכונות מפורשות בצורת `name={value}` תמיד עוקפות את ברירות המחדל של מאפייני העזר.

| קטגוריה | מאפייני עזר | מתורגם אל |
| --- | --- | --- |
| קביעות משטח מוגדרות מראש | `card`, `raised`, `pill`, `suggested`, `destructive` | ערכי `radius`, `fill` ו־`padding` מוגדרים מראש (`card` = רדיוס/ריפוד 12pt על `card_bg_dark`; `pill` = רדיוס מלא + ריפוד 8pt). |
| רדיוס פינות | `rounded-none`, `rounded-sm` (4pt), `rounded` (8pt), `rounded-lg` (12pt), `rounded-xl` (18pt), `rounded-full`, `rounded-N` | `radius` בנקודות (או `"full"`). שלבו עם `corner_style="continuous"` על `Box` לפינות squircle. |
| מילוי והדרגות צבע | `bg-COLOR`, `bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | `fill` אחיד או `LinearGradient`; ראו [צבעים והדרגות צבע](graphics.md#linear-gradients). |
| גבולות | `border` (1pt), `border-N`, `border-COLOR` | `border_width` בנקודות ו־`border_color`. |
| גודל וריווח | `w-N`, `w-N%`, `w-full`, `h-N`, `h-N%`, `h-full`, `basis-N`, `p-N`, `gap-N` | `width`, `height`, `flex_basis`, `padding` ו־`gap`. |
| טיפוגרפיה | `text-sm` (12pt), `text-base` (16pt), `text-lg` (20pt), `text-xl` (24pt), `title` (32pt), `text-COLOR` | `font_size` ו־`fill` של הטקסט; ראו [טקסט וגופנים](layout/text.md). |
| גלישת שורות וחריגה | `whitespace-*`, `wrap-*`, `overflow-*`, `overflow-x-*`, `overflow-y-*` | כללי גלישת טקסט וחיתוך גלילה. |

## חריגה וגלילה

הגדירו `overflow` (או `overflow_x` ו־`overflow_y`) על `Box` כדי לחתוך ילדים ולהנפיש היסטי גלילה:

- `"auto"`: מציג פס גלילה כשהתוכן חורג
- `"scroll"`: מציג תמיד פס גלילה
- `"hidden"`: חותך תוכן וגולל מתוך הקוד ללא פס גלילה
- `"visible"`: מאפשר לילדים לחרוג מעבר לתיבה (שני הצירים חייבים להיות `"visible"`)

```ebi-demo-open
fn Row(label: String, color: String): Element {
    return <Box shrink-0 p-12 rounded-lg fill={Color(color)}>
        <Text text-lg>{label}</Text>
    </Box>
}

let viewport = <Box w-54% h-52% flex-col p-10 gap-8 rounded-xl bg-card_bg_dark
    overflow-y-auto x_align={Align.Center} y_align={Align.Center}>
    {Row("01 · Start", "blue4")}
    {Row("02 · Keep going", "purple4")}
    {Row("03 · Almost there", "green5")}
    {Row("04 · End", "orange5")}
</Box>
viewport
wait(400ms)
viewport.scroll_to(y=100%, duration=1.3s, ease="smootherstep")
wait(400ms)
viewport.scroll_to(y=0%, duration=1.3s, ease="smootherstep")
```

```ebi-signature
view.scroll_to(
    to?: List<Length, 2> | List<Percent, 2>,
    x?: Length | Percent, y?: Length | Percent,
    line?: Number, range?: CodeRange,
    align: "nearest" | "start" | "center" | "end" = "nearest",
    duration: Duration = 300ms, ease: Easing = "spring"
): Animation
```

העבירו `to` עבור שני הצירים, `x` או `y` עבור ציר יחיד, או `line` / `range` בבלוק [קוד](code.md) (מספרי שורות המתחילים מ־1). קשרו `scroll={offset}` בכמה תצוגות והנפישו את `offset` עם `animate(...)` כדי לגלול אותן בסנכרון מלא.

## הצמדות ושאילתות פריסה

השתמשו ב־`Attach` כדי לשמור תווית, תג או הערה מוצמדים לרכיב אחר בזמן שהוא זז, משנה גודל או מסתובב:

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])` ממקם את מרכז התחתית של `badge` בגובה 6 נקודות מעל מרכז החלק העליון של `card` לפי התיבה התוחמת המיושרת לצירים שלו לאחר פריסה וסיבוב (ללא ילדים חורגים) ומרכיב את שני הרכיבים. השאירו את `child.position` על אפס והנפישו את `offset` לתנועה יחסית. להדגמה חיה המשלבת `Attach` עם מצלמה דו־ממדית נעה, ראו [סצנות דו־ממד ותלת־ממד](elements/scenes.md#2d-scenes-and-cameras).

כדי לבדוק גאומטריית פריסה התחלתית סטטית לפני הרכבה (ללא ערוצי אנימציה):

| פונקציה | מחזירה |
| --- | --- |
| `element_bounds(item, within=group)` | נקודות `{min, max}` ביחס למרכז הקנבס. |
| `element_anchor(item, at=[50%, 50%], within=group)` | נקודה בעוגן אחוזי על גבולות `item`. |
| `local_to_world(item, point, within=group)` | ממפה מקואורדינטות מקומיות של `item` (ראשית בפינה השמאלית העליונה ב־`Box`) לקואורדינטות הקנבס. |
| `world_to_local(item, point, within=group)` | מיפוי הפוך מקואורדינטות הקנבס לקואורדינטות המקומיות של `item`. |

השמטת `within` מחשבת פריסה עבור `item` בנפרד.
