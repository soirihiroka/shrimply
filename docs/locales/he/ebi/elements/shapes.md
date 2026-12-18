# צורות ואייקונים

## נתיבים וקטוריים

השתמשו ב-`Path` כדי לצייר קווים שבורים, קשתות מעגליות וצורות וקטוריות סגורות. כל מקטע מתחיל במקום שבו המקטע הקודם הסתיים: `{to = [x, y]}` מצייר קו ישר, ו-`{center = [cx, cy], sweep = angle}` סוחף קשת סביב `center` (זוויות חיוביות נעות עם כיוון השעון; `360deg` מצייר מעגל שלם).

```ebi-demo-open
mut turn = 0.25

let ribbon = Path(
    position = [-145pt, 0pt],
    start = [-38pt, 34pt],
    segments = [
        { to = [-38pt, -12pt] },
        { center = [-19pt, -12pt], sweep = 180deg },
        { to = [0pt, 12pt] },
        { center = [19pt, 12pt], sweep = -180deg },
        { to = [38pt, -34pt] },
    ],
    width = 6pt,
    cap = "round",
    fill = LinearGradient(
        angle = 35deg,
        stops = [{ offset = 0, color = Color("blue2") }, { offset = 1, color = Color("green2") }]
    )
)

let arch = Path(
    position = [0pt, 0pt],
    start = [-32pt, 34pt],
    segments = [
        { to = [-32pt, -2pt] },
        { center = [0pt, -2pt], sweep = 180deg },
        { to = [32pt, 34pt] },
    ],
    closed = true,
    fill = LinearGradient(
        angle = 135deg,
        stops = [{ offset = 0, color = Color("purple2") }, { offset = 1, color = Color("purple4") }]
    )
)

let track = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }],
    closed = true,
    width = 6pt,
    fill = Color("dark2")
)
let sweep = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }, { center = [0pt, 0pt], sweep = 120deg }],
    width = 6pt,
    cap = "round",
    progress = turn,
    span = 0.25,
    fill = Color("orange3")
)

arch
track
sweep
<Animation>
    <Animation flow="sequence">
        {ribbon.create(duration = 1s)}
        {wait(400ms)}
        {ribbon.uncreate(duration = 1s)}
    </Animation>
    <Animation flow="sequence">
        {arch.scale_to(1.12, duration = 1.2s, ease = "smootherstep")}
        {arch.scale_to(1, duration = 1.2s, ease = "smootherstep")}
    </Animation>
    {animate(turn, to = 1, duration = 2.4s, ease = "linear")}
</Animation>
```

- נתיבים פתוחים מקבלים כברירת מחדל קו מתאר בעובי `1pt` (`width=1pt`). נתיבים סגורים (`closed=true`) מחברים את הנקודה האחרונה חזרה ל-`start` וממלאים את פנים הצורה, אלא אם מגדירים במפורש עובי קו `width`.
- `cap` מקבל `"butt"` (ברירת מחדל), `"round"` או `"square"`; `join` מקבל `"round"` (ברירת מחדל), `"bevel"` או `"miter"`.
- בכל `Path` בעל קו מתאר, `progress` (`0..1`, ברירת מחדל `1`) ממקם את הקצה המוביל כשבר מאורך הנתיב ו-`span` (`0..1`, ברירת מחדל `1`) מגביל את השובל הגלוי מאחוריו.
- עצבו נתיבים באמצעות [צבעים או מעברי צבע ליניאריים](../graphics.md) והנפישו אותם בעזרת [שיטות אנימציה](../animation.md#animation-methods) כגון `create()`, `write()` ו-`transform_to(...)`. לעיוות רשתות קואורדינטות וקווים שבורים באמצעות פונקציית מיפוי דו-ממדית, ראו [רשתות ונתיבים ניתנים לעיוות](../charts/functions-and-data.md#deformable-grids-and-paths).

## שובלי תנועה

`TracedPath(marker, window=850ms)` מצייר שובל הניתן לדילוג בזמן העוקב אחר פרק הזמן האחרון `window` של `marker.position` (ברירת מחדל `1s`). הוסיפו את `marker` אחרי השובל כדי לצייר אותו מעליו:

```ebi-scene
../scenes/traced_path.ebi
```

- מרכזו את הסמן (`x_align={Align.Center}`, `y_align={Align.Center}`), השתמשו בקואורדינטות בנקודות עבור `position`, ומקמו את שני האלמנטים ברמה העליונה או בתוך `Box` אחד בגודל קבוע עם `absolute` על הסמן (שמרו את שניהם מחוץ לרשימות `sig` חיות).
- הגדילו את `samples` (ברירת מחדל `64`) עבור פניות חדות יותר, ועצבו את הקו באמצעות `width`, `fill`, `opacity`, `cap` ו-`join`.

## אייקונים

השתמשו ב-`Icon` כדי לרנדר גרפיקה וקטורית ניתנת לשינוי גודל מתוך קטלוגי האייקונים המובנים של Ebi, צבועה באמצעות `fill` או [כלי עזר למעברי צבע](../graphics.md#linear-gradients):

```ebi-demo-open
mut folder_size = 56pt

let folder = <Icon
    name="document-open-symbolic"
    set="adw"
    width={folder_size}
    fill="blue2"
    position={[-135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let mail = <Icon
    name="mail"
    set="fluent"
    variant="filled"
    w-56
    fill="light1"
    position={[0pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let star = <Icon
    name="star"
    set="material"
    variant="rounded"
    w-60
    bg-linear-to-br
    from-yellow1
    to-orange3
    position={[135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>

folder
mail
star

<Animation>
    <Animation flow="sequence">
        <Animation>
            {folder.shift([0pt, -28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(-14deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 84pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
        {wait(200ms)}
        <Animation>
            {folder.shift([0pt, 28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(0deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 56pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
    </Animation>
    <Animation flow="sequence" padding_start={250ms}>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 450ms, ease = "smootherstep")}
            {mail.scale_to(0.85, duration = 450ms, ease = "smootherstep")}
        </Animation>
        <Animation>
            {mail.shift([0pt, -48pt], duration = 650ms, ease = "spring")}
            {mail.scale_to(1.32, duration = 650ms, ease = "spring")}
            {mail.fill_to(Color("green2"), duration = 650ms)}
        </Animation>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 550ms, ease = "smootherstep")}
            {mail.scale_to(1, duration = 550ms, ease = "smootherstep")}
            {mail.fill_to(Color("light1"), duration = 550ms)}
        </Animation>
    </Animation>
    <Animation padding_start={450ms}>
        <Animation flow="sequence">
            <Animation>
                {star.shift([0pt, -26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1.4, duration = 750ms, ease = "smootherstep")}
            </Animation>
            <Animation>
                {star.shift([0pt, 26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1, duration = 750ms, ease = "smootherstep")}
            </Animation>
        </Animation>
        {star.rotate_to(360deg, duration = 1.5s, ease = "smootherstep")}
    </Animation>
</Animation>
```

| `set` | קטלוג | `variant` |
| --- | --- | --- |
| `"adw"` (ברירת מחדל) | Adwaita ו-GNOME Icon Development Kit | `"symbolic"` (סיומת `-symbolic` אופציונלית ב-`name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (ברירת מחדל), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (ברירת מחדל), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

הגדירו ממד אחד (`width` או `height`) לשינוי גודל פרופורציונלי, או את שניהם כדי למרכז את האייקון בתוך התיבה תוך שמירה על יחס הגובה-רוחב. ניתן גם לקרוא ל-`Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
