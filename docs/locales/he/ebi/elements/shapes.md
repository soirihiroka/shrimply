# צורות ואייקונים

## נתיבים וקטוריים

השתמשו ב-`Path` כדי לצייר קווים שבורים, קשתות מעגליות וצורות וקטוריות סגורות. כל מקטע מתחיל במקום שבו המקטע הקודם הסתיים: `{to = [x, y]}` מצייר קו ישר, ו-`{center = [cx, cy], sweep = angle}` סוחף קשת סביב `center` (זוויות חיוביות נעות עם כיוון השעון; `360deg` מצייר מעגל שלם).

```ebi-demo-open
mut head = 0.25

Path(start=[-110pt, -24pt], segments=[
    {to=[-58pt, -24pt]},
    {center=[-58pt, 0pt], sweep=90deg},
    {to=[-34pt, 32pt]},
], width=6pt, cap="round", fill=Color("blue2"))

Path(position=[18pt, 0pt], start=[26pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, fill=Color("purple3"))

Path(position=[102pt, 0pt], start=[28pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, width=5pt, cap="round", progress=head, span=0.35, fill=Color("orange3"))

animate(head, to=1, duration=1.8s, ease="linear")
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
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | קטלוג | `variant` |
| --- | --- | --- |
| `"adw"` (ברירת מחדל) | Adwaita ו-GNOME Icon Development Kit | `"symbolic"` (סיומת `-symbolic` אופציונלית ב-`name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (ברירת מחדל), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (ברירת מחדל), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

הגדירו ממד אחד (`width` או `height`) לשינוי גודל פרופורציונלי, או את שניהם כדי למרכז את האייקון בתוך התיבה תוך שמירה על יחס הגובה-רוחב. ניתן גם לקרוא ל-`Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
