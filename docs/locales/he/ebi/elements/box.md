# תיבה ופריסה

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

כאשר התיבות משנות את גודלן, `gap-10` שומר על מרווח של 10 נקודות בין האריחים
בשורה הראשונה. `justify-between` מחלק את המרווח הפנוי בין האריחים. עם
`justify-around`, המרווחים החיצוניים הם בחצי מרוחב המרווחים שבין האריחים.

בדוגמאות ההתרחבות, האריחים הכחול והירוק שומרים על גודלם לאורך הציר הראשי
באמצעות `shrink-0`. האריחים הסגול והכתום מתחילים מגודל ה-`basis-*` שלהם
ומתכווצים כאשר אוזל המקום. כאשר יש מקום להתרחב, הכתום תופס פי שניים יותר
מהמקום הפנוי לעומת הסגול. הדבר משנה את הרוחב בשורה ואת הגובה בעמודה.

השתמשו ב-[אנימציה](../animation.md) כדי לתזמן מתי פעולות מתנגנות. המרווח והריפוד שלה מוגדרים באמצעות משכי זמן.

## סידור ילדים

תיבת `Box` שקופה כברירת מחדל ועורמת את ילדיה אנכית. `Box` רגילה ממלאת את הרוחב הזמין ומקבלת את גובהה מילדיה. השתמשו ב-`flex-row` לזרימה אופקית או ב-`flex-col` לזרימת flex אנכית. תיבת flex ללא רוחב מוגדר מתאימה את עצמה לתוכנה במסגרת הרוחב הזמין. הוסיפו `w-full` כדי למלא את המרחב הזה.

| מאפיינים שימושיים | השפעה |
| --- | --- |
| `gap-8`, `p-16` | הוספת מרווח בין ילדים או סביב התוכן. |
| `items-start`, `items-center`, `items-end` | יישור ילדים לרוחב ציר הזרימה. |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | חלוקת ילדים לאורך ציר הזרימה. |
| `grow`, `shrink`, `basis-80` | שליטה באופן שבו ילד מנצל את המקום הפנוי. |
| `flex-wrap` | פתיחת שורה או עמודה חדשה כאשר אוזל המקום לילדים. |

## קביעת גודל ומיקום אלמנטים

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

האריח הראשון שומר על רוחב של 66 נקודות. השני מתחיל מבסיס של 48 נקודות ומתרחב לתוך המקום הפנוי. השלישי מתחיל ב-28% מרוחב התוכן של השורה. בשורה השנייה, `flex-wrap` מעביר אריחים לשורות חדשות ככל שהמיכל נעשה צר יותר.

השתמשו ב-`w-240` או ב-`h-100` כדי להגדיר גודל בנקודות. כמו ב-Tailwind, `w-full` הוא קיצור עבור `width={100%}`. הוא משתמש ברוחב התוכן של ההורה לאחר הריפוד, או ברוחב הקנבס עבור אלמנט ברמה העליונה. בשורת flex הוא עשוי להתכווץ כדי לחלוק מקום עם אחיו. השתמשו ב-`shrink-0` כאשר הפריט חייב לשמור על רוחבו המלא.

השתמשו ב-`width={60%}` עבור אחוזים אחרים, או ב-`h-full` כדי למלא את הגובה המוגדר של ההורה. מאפיינים מפורשים גוברים על מאפייני עזר.

השתמשו ב-`x_align={Align.Center}` או ב-`y_align={Align.End}` כדי ליישר את האלמנט עצמו. `position={[x, y]}` מזיז אותו. ילד עם `absolute` יכול לחפוף מעל אחיו בלי לתפוס מקום בזרימה. לתיבה חתוכה וניתנת לגלילה, ראו [גלילה](#scrolling).

## חומרי משטח

`Box` מקבלת `material` לצד מאפייני הפריסה הרגילים שלה.
`corner_style="continuous"` מרכך את המעבר מכל צלע ישרה
אל תוך הפינה.

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("yellow1").alpha(24%))
let press_example = <Box w-full h-108 rounded-18 corner_style="continuous" fill="purple5"/>
let highlight = sheen(sweep = sweep, shade = Color("dark4"), shine = Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Press ripple</Text>
        {press_example}
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader = highlight)}/>
    </Box>
</Box>

<Animation flow="parallel">
    {press_example.ripple(tint = Color("purple1").alpha(85%), origin = [0.27, 0.58], grain = 0.65)}
    {animate(progress, to = 1, duration = 1.8s, ease = "linear")}
</Animation>
wait(350ms)
```

- `Material.glass` דוגם ציור קודם באותה שכבה. הוא שובר ומטשטש את הרקע
  שמתחתיו. השפה המוארת והשיפוע הכהה יותר מגיבים לבהירות הרקע הגווני.
  הגדירו את `blur` לסטיית התקן הגאוסיאנית בנקודות, ואת `refraction` לשבירה
  המרבית בנקודות. שנו את ערך ה-alpha של ה-`tint` כדי להתאים את עוצמת הגוון.
- `Material.shader` מריץ פונקציית GPU ישירות על משטח התיבה.
  ארגומנט `sig` מקושר מעדכן את השיידר בכל פעם שהאות משתנה.
  ראו [פונקציות GPU](../functions.md#gpu-functions) לשדות של `ShaderContext`.

### נייר

`Material.paper` מציג סיבים עדינים ורעש גרדיאנט קל על גבי גיליון חלק.
הגדירו `color` עבור הגוון הבסיסי של הגיליון, `grain` בין 0 ל-1 עבור
עוצמת המרקם, ו-`scale` בין 0.01 ל-100 לקביעת גודל המרקם. הגימור נע
ומסתובב יחד עם התיבה.

הגדירו `seed` למספר שלם עבור דוגמה חוזרת ועקבית. ערכי seed שבריים
ממזגים בין דוגמאות שכנות. הנייר הכחול למטה מנפיש את `seed` מ-0
ל-2 ובחזרה.

```ebi-demo-open
let white = Material.paper()
let blue = Color("blue1")
mut seed = 0
sig blue_paper = Material.paper(color = blue, seed = seed)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Paper</Text>
        <Box w-full h-144 rounded-4 material={white}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Blue paper</Text>
        <Box w-full h-144 rounded-4 material={blue_paper}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-144 rounded-4 material={Material.eggshell(color = blue)}/>
    </Box>
</Box>

animate(seed, to = 2, duration = 3s, ease = "linear")
animate(seed, to = 0, duration = 3s, ease = "linear")
```

### קליפת ביצה

`Material.eggshell` מעניק למשטח גימור מגורען ועדין עם וריאציה טונלית רכה
מתחת לגרגירים. הדוגמית הימנית משתמשת באותו כחול כמו הנייר שלצידה.
קליפת ביצה מקבלת את אותם בקרים: `color`, `grain` ו-`scale`.

### שיש

`Material.marble` מצייר אבן עם עורקים רכים. `color` ו-`vein` מקבלים כברירת
מחדל את ערכי Adwaita `light1` ו-`light5`. `contrast` קובע את עוצמת העורקים
בין 0 ל-1 וברירת המחדל שלו היא 0.35. `scale` קובע את גודל הדוגמה בין 0.01
ל-100, כאשר ערכים גדולים יותר יוצרים מרווחים רחבים יותר. העורקים נשארים
מקובעים לתיבה כשהיא נעה או מסתובבת.

```ebi-demo-open
let cool = Material.marble(color = Color("blue1"), vein = Color("blue5"), contrast = 0.65)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-128 rounded-8 material={Material.marble()}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Blue marble</Text>
        <Box w-full h-128 rounded-8 material={cool}/>
    </Box>
</Box>
```

### קווקווים

`Material.hatches` מצייר אגודות חופפות של משיכות דיו עדינות מעל המילוי של
התיבה. ברירת המחדל מניחה 50 משיכות לכל 100 נקודות, כל אחת ברוחב 0.45 נקודות,
בכיוונים משתנים סביב `45deg`. שנו את `density` כדי להתאים את הצפיפות, את
`width` כדי לשנות את העובי, ואת `length` כדי לשנות את קנה המידה של האגודות.
`roughness` מגוון את כיווני המשיכות בין 0 ל-1. הגדירו `crosshatch = false`
לקבלת קבוצת כיוונים אחת.

```ebi-demo-open
let ink = Color("dark4").alpha(72%)
<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-128 rounded-8 fill="light2" material={Material.hatches(color = ink)}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">One main angle</Text>
        <Box w-full h-128 rounded-8 fill="light2"
            material={Material.hatches(color = ink, crosshatch = false)}/>
    </Box>
</Box>
```

## אפקטי אדווה

`box.ripple()` מפעיל גל לחיצה חולף מעל תיבה. הוא מתחיל מ-`origin`, שברירת
המחדל שלו היא המרכז. השתמשו ב-`[0, 0]` עבור הפינה השמאלית העליונה או
ב-`[1, 1]` עבור הפינה הימנית התחתונה. הגדירו `tint` כדי לשנות את הצבע
ו-`grain=0` כדי להסיר את הנצנוצים בשוליים.

ברירת המחדל נמשכת `825ms` עם עקומת הלחיצה `fast_out_slow_in` של Android
ושחרור ליניארי. הגדירו `duration` כדי לשנות את משך שני השלבים, או ספקו
`ease` כדי לשלוט בגל לאורך כל האפקט. עקומת ההאצה יכולה להיות שם כגון
`"linear"` או [עקומה](../types/curves.md) סקלרית (`Curve`) שממפה זמן
מנורמל להתקדמות הגל מ-0 ל-1.

## גלילה

הגדירו `overflow` (או `overflow_x` ו-`overflow_y`) על `Box` כדי לחתוך ילדים
ולהנפיש את מיקום הגלילה:

- `"auto"` — הצגת פס גלילה כאשר התוכן גולש
- `"scroll"` — הצגת פס גלילה תמיד
- `"hidden"` — חיתוך התוכן וגלילה בצורה תכנותית
- `"visible"` — מתן אפשרות לילדים לחרוג מעבר לתיבה (שני הצירים חייבים להיות `"visible"`)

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

השתמשו ב-`to` עבור שני הצירים, ב-`x` או `y` עבור ציר יחיד, או ב-`line` / `range`
עם [קוד](../code.md) (מספרי השורות מתחילים מ-1). הגדירו `scroll={offset}` על
מספר תצוגות והנפישו את `offset` באמצעות `animate(...)` כדי לגלול אותן בסנכרון.
