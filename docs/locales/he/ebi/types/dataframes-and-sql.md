# DataFrames ו-SQL

Ebi מאפשר לכם להתמיר רשימות מוקלדות של רשומות באמצעות פעולות עמודה של
`DataFrame` או באמצעות SQL מוטמע דרך `query<T>`. שתי הדרכים מפיקות נתונים
מוקלדים המוכנים לשימוש ב[תרשימים](../elements/charts.md).

## DataFrames

```ebi-demo
type Shot = { name: String, frames: Number }
let shots: List<Shot> = [
    {name="Wide shot", frames=120},
    {name="Cutaway", frames=36},
    {name="Close-up", frames=72},
    {name="End card", frames=48}
]
let frame = DataFrame(shots)
let minimum_frames = reflect(48)
frame[frame["frames"] >= minimum_frames].sort_values("frames", ascending=false)
```

שנו את **Minimum Frames** כדי להתאים את סף הסינון. קראו ל-`.to_list()` כאשר
אתם זקוקים לשורות או לעמודה בחזרה כ-`List` מוקלדת.

### פעולות על שורות ועמודות

| פעולה | מטרה |
| --- | --- |
| `df["value"]` | חילוץ עמודה מוקלדת (`Series`). |
| `df.select(["x", "y"])` | שמירה על עמודות מסוימות בלבד. |
| `df[df["value"] > 0]` | סינון שורות באמצעות מסכה בוליאנית שנבנתה מתוך `df`. |
| `df.assign(ratio=df["x"] / df["y"])` | הוספה או החלפה של עמודה. |
| `df.sort_values("value", ascending=false)` | מיון שורות. |
| `df.head(5)`, `df.tail(5)` | בחירת השורות הראשונות או האחרונות. |
| `df.groupby("category").agg({value="sum"})` | צבירת שורות לפי קבוצה. |
| `df.merge(other, on="id", how="left")` | מיזוג טבלאות לפי עמודת מפתח. |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | סיכום עמודה. |
| `df["value"].isna()`, `.fillna(0)` | זיהוי או החלפה של ערכים חסרים. |
| `df.dropna(subset=["value"])` | הסרת שורות עם ערכים חסרים בעמודות נבחרות. |

כל פעולה מחזירה `DataFrame` חדש ובלתי ניתן לשינוי. שמות עמודות חייבים להיות
ליטרלים, ומסכות בוליאניות חייבות להגיע מתוך ה-`DataFrame` המסונן.

## שאילתות SQL

השתמשו ב-`query<T>` כדי להריץ SQL מול רשימה מוקלדת אחת או יותר של רשומות
ולקבל בחזרה `List<T>` מאומתת:

```ebi-demo
type Caption = { speaker: String, words: Number }
let captions: List<Caption> = [
    {speaker="Narrator", words=8},
    {speaker="Guest", words=15},
    {speaker="Host", words=23}
]
let minimum_words = reflect(10)
query<Caption>(
    "SELECT speaker, words FROM captions WHERE words >= {minimum_words} ORDER BY words",
    tables={captions=captions},
)
```

שנו את **Minimum Words** כדי לסנן את שורות התוצאה. השתמשו ב-`{value}` בתוך
מחרוזת ה-SQL כדי לקשור פרמטרים בבטחה, או ב-`SqlIdent(name)` כדי לצטט מזהה
דינמי. `query<Caption>` מאמת שהעמודות המוחזרות תואמות ל-`Caption`. השתמשו ב-
`Option<T>` עבור עמודות הניתנות לערך ריק (nullable) וב-`ORDER BY` בכל פעם
שסדר השורות חשוב.
