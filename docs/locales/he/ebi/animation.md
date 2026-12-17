# אנימציה

Ebi פורס אנימציות בזמן בדיוק כפי ש־[Box](layout.md) פורס אלמנטים במרחב. `Animation` מתזמן את ילדיו. המאפיינים `gap`, `padding` ו־`margin` שלו מקבלים משכי זמן כגון `250ms`, בעוד הצורות עדיין משתמשות בנקודות או באחוזים עבור מיקומן.

```ebi-demo-open
fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} font_weight={650} fill="light1" position={[x, 37%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let rise = [0%, -44%]
let fall = [0%, 44%]

fn bob(item: Element, leg: Duration): Animation {
    return <Animation flow="sequence">
        {item.shift(rise, duration=leg, ease="smootherstep")}
        {item.shift(fall, duration=leg, ease="smootherstep")}
    </Animation>
}

fn square(x: Percent, color: Color): Element {
    return <Box w-32 h-32 rounded-6 fill={color} position={[x, 16%]}
        x_align={Align.Center} y_align={Align.Center} />
}

let blue = square(-33%, Color("blue3"))
let violet = square(-11%, Color("purple3"))
let orange = square(11%, Color("orange2"))
let green = square(33%, Color("green3"))

<Animation>
    {caption(-33%, "Parallel")}
    {caption(-11%, "Sequence")}
    {caption(11%, "Offset")}
    {caption(33%, "Repeat")}
    {blue}{violet}{orange}{green}
</Animation>

<Animation duration={3s}>
    <Animation flow="parallel">
        {bob(blue, 950ms)}
        {blue.rotate_to(180deg, duration=1.9s, ease="linear")}
    </Animation>
    <Animation flow="sequence" padding={150ms} gap={180ms}>
        {violet.shift(rise, duration=650ms, ease="smootherstep")}
        <Animation margin_start={150ms}>
            {violet.rotate_to(180deg, duration=650ms, ease="linear")}
        </Animation>
        {violet.shift(fall, duration=650ms, ease="smootherstep")}
    </Animation>
    <Animation position_mode="absolute" offset={750ms}>
        {bob(orange, 650ms)}
    </Animation>
    {bob(green, 350ms).repeat(4)}
</Animation>
```


## זרימה וריווח

| פקד | השפעה על ציר הזמן |
| --- | --- |
| `flow="parallel"` | הילדים פועלים יחד כברירת מחדל. לכל ילד משך זמן משלו. קבוצה בגודל אוטומטי מקבלת את הטווח הארוך ביותר שבזרימה בתוספת הריפוד שלה. |
| `flow="sequence"` | הילדים מתנגנים לפי הסדר. גם פקודות אנימציה ברמה העליונה מתנגנות לפי הסדר. |
| `gap` | מכניס זמן בין ילדים סמוכים בתוך רצף. |
| `stagger={150ms}` | בזרימה מקבילה, מוסיף 150ms להשהיית ההתחלה של כל ילד עוקב. ילדים אבסולוטיים שומרים על התזמון שלהם ואינם נספרים בהשהיה. |
| `padding`, `padding_start`, `padding_end` | שומרים זמן בתחילת קבוצה ובסופה. `padding` קובע את שני הצדדים, והמאפיינים הייעודיים לכל צד יכולים לדרוס אותו. |
| `margin`, `margin_start`, `margin_end` | שומרים זמן סביב ילד בזרימה של ההורה שלו. `margin` קובע את שני הצדדים. |
| `wait(500ms)` | מוסיף השהיה מפורשת כילד או כפקודה ברמה העליונה. |
| `wait_until("reveal", at=2s)` | משהה את הסצנה הנוכחית עד שתי שניות מתחילת מקור ה-Ebi. |


### סנכרון עם קריינות

השתמשו ב-`wait_until` ישירות בסקריפט הכניסה, פעם אחת לכל שם ליטרלי ייחודי. סימן (cue) חייב להגיע עם סיום האנימציה הקודמת או אחריה. הפעולה הבאה מתחילה בסימן, כך שעריכת השהיה מוקדמת משאירה סימנים מאוחרים יותר בזמנים שצוינו להם.

```ebi-scene
scenes/cues.ebi
```

ב-Shrimply, גררו שם לאורך תחתית קליפ ה-Ebi כדי לשנות את הזמן שלו עבור אותו קליפ. הסמן נצמד לפריים של הפרויקט ונשאר בתוך ההשהיות הזמינות. שחררו כדי לשמור עריכה אחת, או בטלו כדי לשחזר את הזמן הקודם. לידיות החיתוך של הקליפ יש עדיפות בקצוות. תוויות מופיעות במעבר המקורי ברמה העליונה. ניתן גם לערוך את הזמן בחלונית הבדיקה, כולל כשהתוויות קרובות מדי מכדי להופיע. ה-CLI מקבל דריסת משך זמן כגון `--set cue.reveal='"3/2s"'`.

## יישור פעולות בתוך משך קבוע

הגדירו `duration` לקבוצה כדי להעניק לה חלון זמן. השתמשו ב־`justify` כדי לחלק את הזמן הפנוי שבתוך החלון, לאחר ריפוד, מרווחים ושוליים. לכל ריבוע למטה יש אותה עלייה, אותה ירידה וחלון של שלוש שניות.

```ebi-demo-open
type Alignment = "start" | "center" | "end" | "between" | "around" | "evenly"

fn compare(x: Percent, mode: Alignment): Animation {
    let tile = <Box w-22 h-22 rounded-5 bg-blue3 position={[x, 20%]}
        x_align={Align.Center} y_align={Align.Center} />
    return <Animation>
        <Text font_size={10pt} fill="light1" position={[x, 39%]}
            x_align={Align.Center} y_align={Align.Center}>{mode}</Text>
        {tile}
        <Animation flow="sequence" duration={3s} justify={mode}>
            {tile.shift([0%, -50%], duration=550ms, ease="smootherstep")}
            {tile.shift([0%, 50%], duration=550ms, ease="smootherstep")}
        </Animation>
    </Animation>
}

<Animation>
    {compare(-40%, "start")}
    {compare(-24%, "center")}
    {compare(-8%, "end")}
    {compare(8%, "between")}
    {compare(24%, "around")}
    {compare(40%, "evenly")}
</Animation>
```

- `start`, `center` ו־`end` ממקמים את הרצף כבלוק אחד. בזרימה מקבילית, `center` ו־`end` מיישרים כל ילד בנפרד ביחס לחלון.
- `between` ממקם את כל הזמן הפנוי בין התנועות, כך שהריבוע הזה נשאר הכי הרבה זמן למעלה.
- `around` נותן לקצוות החיצוניים מחצית מהזמן הפנוי שבין התנועות. `evenly` מעניק לכל מרווח חלק שווה.

## קביעת גודל, היסט וחיתוך של קבוצה

| פקד | השפעה על ציר הזמן |
| --- | --- |
| `duration="auto"` | ברירת המחדל. מודד את ילדי הקבוצה שנמצאים בזרימה. |
| `duration="match_parent"` | משתמש במשך התוכן של ההורה המוגבל לאחר ריפוד ושולי הילד. העניקו להורה משך קבוע או משך שנפתר מההורה שלו. |
| `offset` | מזיז ילד מוקדם יותר או מאוחר יותר ממועד ההתחלה המתוזמן שלו. ילד יחסי שומר על המשבצת המקורית שלו ברצף. |
| `position_mode="absolute"` | ממקם ילד מתחילת התוכן של ההורה, בתוספת ההיסט ושולי הפתיחה שלו. הוא אינו תופס זמן בזרימה של ההורה. |
| `overflow="hidden"` | ברירת המחדל. חותך פעולות של ילדים לגבולות חלון הקבוצה. תנועה שנחתכה שומרת על הערך שאליו הגיעה בגבול. |
| `overflow="visible"` | מאפשר לילדים להמשיך לפעול מעבר לחלון הקבוצה, בתוך מגבלות זמן עוטפות אם ישנן. |


```ebi-demo-open
fn marker(x: Percent, color: Color): Element {
    return <Box w-30 h-30 rounded-6 fill={color} position={[x, 18%]}
        x_align={Align.Center} y_align={Align.Center} />
}

fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} fill="light1" position={[x, 39%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let blue = marker(-33%, Color("blue3"))
let purple = marker(-11%, Color("purple3"))
let orange = marker(11%, Color("orange2"))
let green = marker(33%, Color("green3"))
let rise = [0%, -46%]
let fall = [0%, 46%]

fn round_trip(item: Element, clipping: "hidden" | "visible"): Animation {
    return <Animation flow="sequence" duration={1.5s} overflow={clipping}>
        {item.shift(rise, duration=1s, ease="linear")}
        {item.shift(fall, duration=1s, ease="linear")}
    </Animation>
}

<Animation>
    {caption(-33%, "Fill time")}
    {caption(-11%, "Start early")}
    {caption(11%, "Clip")}
    {caption(33%, "Overflow")}
    {blue}{purple}{orange}{green}
</Animation>

<Animation duration={3s} padding={250ms}>
    <Animation duration="match_parent" target={blue}>
        <MoveTo to={Curve(points=[[-33%, 18%], [-33%, -28%], [-33%, 18%]])}
            duration="match_parent" ease="linear" />
    </Animation>
    <Animation flow="sequence" padding_start={250ms} gap={150ms}>
        <Animation offset={-250ms}>
            {purple.shift(rise, duration=750ms, ease="linear")}
        </Animation>
        {purple.shift(fall, duration=750ms, ease="linear")}
    </Animation>
    {round_trip(orange, "hidden")}
    {round_trip(green, "visible")}
</Animation>
```

## שימוש חוזר וחזרה על תוכנית

הציבו `Animation` במשתנה או החזירו אותו מפונקציה, ואז מקמו אותו במקום שבו תרצו שיתנגן. הפונקציה `bob` בהדגמה מחזירה רצף. `bob(green, 350ms).repeat(4)` מנגן אותו ארבע פעמים לצד שאר האובייקטים. השתמשו ב־`.repeat(forever)` עבור מחזור חיובי וסופי שממשיך לרוץ ללא סוף. חלון עוטף בעל משך קבוע יכול לחתוך לולאה בלתי מוגבלת. השתמשו ב־`wait(forever)` כדי להחזיק את הפריים הנוכחי ללא הגבלת זמן.

## מתודות אנימציה

קראו למתודות אלה על אלמנט או על רשימת אלמנטים. פעולה מציגה את היעד שלה כשהיא מתחילה. כדי להציג אלמנט חזותי מוקדם יותר, הניחו את שמו או את ה־XML שלו ישירות בסקריפט או כילד של `Animation`. הגדירו `duration` ו־`ease` לפי הצורך. משך ברירת המחדל הוא `300ms`. ברירת המחדל לתנועה היא `"spring"`, וברירת המחדל לעמעום, מילוי וחשיפה היא `"smootherstep"`.

| מתודה | השפעה |
| --- | --- |
| `move_to([x, y])`, `shift([dx, dy])` | קובעת מיקום או מוסיפה היסט. השתמשו באורכים או באחוזים. |
| `rotate_to(angle)`, `scale_to(number)` | מסובבת או משנה קנה מידה. `Box` מסתובב סביב מרכז מלבן הפריסה הפתור שלו. |
| `transform_to(to)` | משנה צורה אל צורת יעד תוך שמירה על זהות האלמנט המקבל. |
| `transform_from_copy(from)` | מנפיש את האלמנט המקבל מעותק של המקור, ומשאיר את המקור במקומו. |
| `fill_to(color)` | משנה את המילוי. |
| `fade_in()`, `fade_out()` | מנפישה אטימות. |
| `create()`, `uncreate()` | מציירת או מוחקת קו מתאר וקטורי. |
| `write()`, `unwrite()` | משרטטת וממלאת קו מתאר או מוחקת אותו. |
| `grow_from_center()`, `shrink_to_center()` | משנה קנה מידה של אלמנט בעל גודל קבוע, ממורכז ולא מסובב. |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | חושפת או מותחת אופקית מנקודת מוצא. |
| `ripple(origin=[0.5, 0.5], tint=..., grain=1)` | מנגן גל לחיצה חולף לרוחב `Box` (`[0, 0]` בפינה השמאלית העליונה עד `[1, 1]` בפינה הימנית התחתונה; משך ברירת מחדל `825ms`). |

השתמשו ב־`animate(input, to=value, duration=1s)` כדי לשנות [משתנה בר־שינוי](variables.md). העבירו `curve=` כדי להנפיש דרך [פריימי מפתח](types/curves.md).

### תגיות XML לאנימציה

לכל מתודת אנימציה של אלמנט יש גם תגית תואמת המתחילה באות גדולה (כגון `<MoveTo>`, `<Shift>`, `<RotateTo>`, `<ScaleTo>`, `<FadeIn>`, `<FadeOut>`, `<FillTo>`, `<Create>`, `<Write>`, `<TransformTo>` ו-`<Ripple>`) היורשת את `target={element}` מקבוצת `<Animation target={...}>` עוטפת (כמו בדוגמת `duration="match_parent"` למעלה).

### התמרת צורות

```ebi-scene
scenes/transform.ebi
```


העבירו רשימות בגודל זהה כדי להתמיר מספר צורות יחד. הצימוד עוקב אחר סדר הרשימה. עם `match_shapes=true`, גאומטריה מקומית זהה מצומדת ראשונה, תוך התעלמות ממיקום, סיבוב, קנה מידה וצבע. שאר הצורות מצומדות לפי הסדר.

השתמשו באלמנטי `Path` סטטיים או באלמנטי `Box` ריקים עם אורכים קבועים ומילויים אחידים. צמדו קווים פתוחים עם קווים פתוחים, קווים סגורים עם קווים סגורים, וצורות ממולאות עם צורות ממולאות. השתמשו באותן קואורדינטות הורה, יישור, סגנון קו, מסגרת, אפקטים, מתיחה וחשיפה לכל זוג. עבור מסלול ממורכז, הגדירו את שני היישורים של ה-Box ל-`Align.Center`. השאירו ריפוד, חיתוך וחומרים על Box עוטף. ההתמרה שולטת יחד בצורה, מיקום, סיבוב, קנה מידה, מילוי ואטימות.

## בדיקות חזותיות

השתמשו ב־`assert(inside_canvas(card), at=1s)` כדי לתפוס אלמנט שיוצא מחוץ למסך. יחסים נוספים כוללים `above`, `below`, `left_of`, `right_of`, `contains`, `overlaps`, `disjoint` ו־`touches`. לדוגמה, `always(one.above(two))` בודק את התנאי לאורך האנימציה כולה.
