# אוספים

רשימות ומילונים הם מתמידים (persistent) ומשתפים אחסון בין תמונות מצב: כל עריכה
מחזירה ערך חדש בעוד הפניות קיימות שומרות על תוכנן הקודם.

`value.len()` ו-`len(value)` פועלים באופן זהה על מחרוזות, רשימות, מערכים,
מילונים, אובייקטים/מערכים מסוג `Data`, טבלאות `DataFrame` וסדרות (`Series`).
גם פעולות חיפוש משתמשות בתחביר מקבל (receiver), כגון `items.get(0)` ו-`data.keys()`.

## אורכי רשימות בטיפוסים

`List<T, N>` מתאר רשימה של בדיוק `N` איברים. השמטת `N` או כתיבת `_` משאירה
את האורך לא מוגדר:

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

בודק הטיפוסים אוכף אורכים ידועים בהשמות, בקריאות, בערכי החזרה ובקריאות
מוקלדות. `map`, `scan`, `sort` ו-`reverse` משמרים אורך; `zip` לוקח את האורך
הקצר יותר; `concat` מחבר את האורכים.

## פעולות על רשימות

מתודות של רשימות מחזירות רשימות חדשות שאינן ניתנות לשינוי ומקבלות פונקציות
callback בעלות שם, גנריות, מוגנות (guarded) או אנונימיות. לדוגמה,
`[1, 2].append(3).len()` מחושב ל-`3`.

```ebi-demo
fn square(value: Number): Number { return value * value }
fn positive(value: Number): Bool { return value > 0 }
fn combine(total: Number, value: Number): Number { return total + value }

let values = [-2, 1, 3, 3]
let squares = values.map(square)
let positives = values.filter(positive)
let total = values.fold(0, combine)
let running = values.scan(0, combine)
let distinct = values.sort().unique()
let insertion = distinct.bisect_right(3)
{squares=squares, positives=positives, total=total, running=running,
 distinct=distinct, insertion=insertion}
```

| מתודה | התנהגות |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | עריכות בסגנון תור דו-צדדי (deque) משני קצות הרשימה. |
| `get(index)` / `replace_at(index, value)` | קריאה בטוחה (`Option`) או החלפת איבר בלתי ניתנת לשינוי. |
| `map(callback)` / `flat_map(callback)` | התמרה של כל פריט; `flat_map` משרשר את הרשימות המוחזרות. |
| `filter(callback)` | שומר פריטים שעבורם התנאי מחזיר `true`. |
| `reduce(callback)` | מאחד החל מהפריט הראשון (נכשל ברשימה ריקה). |
| `fold(initial, callback)` | מאחד מערך התחלתי מפורש. |
| `scan(initial, callback)` | מחזיר את הצובר לאחר כל פריט (משמר אורך). |
| `any` / `all` / `find` / `position` | תנאים מקצרים (`find` ו-`position` מחזירים `Option`). |
| `enumerate()` / `zip(other)` | מחזיר רשומות `{index, value}` או `{left, right}` (`zip` נעצר ברשימה הקצרה יותר). |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | בוחר תת-רשימות לפי אותם כללים כמו תחביר החיתוך. |
| `reverse()` | הופך את הסדר מבלי לשנות את המקור. |
| `sort(key=..., reverse=false)` | מיון יציב; פונקציית `key` סקלרית אופציונלית מחושבת פעם אחת לכל פריט. |
| `unique(key=...)` | שומר את המופע הראשון של כל מפתח סקלרי לפי סדר הקלט. |
| `bisect_left(value, lo=..., hi=...)` | אינדקס הכנסה לפני מפתחות שווים בקלט ממוין בסדר עולה. |
| `bisect_right(value, lo=..., hi=...)` | אינדקס הכנסה אחרי מפתחות שווים בקלט ממוין בסדר עולה. |

## חיתוך (slicing) ומערכים

השתמשו ב-`items[start:end:step]` כדי לחתוך רשימה או `Array<T>`. קצה הסיום אינו
כלול, ניתן להשמיט כל גבול, גבולות שליליים נספרים מהסוף, וצעד שלילי עובר לאחור.
צעד ברירת המחדל הוא `1` (צעד של אפס הוא שגיאה).

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

חיתוכים רציפים משתפים את אחסון האוסף. ב-`Array<T>`, החיתוך פועל לאורך הציר
הראשון ושומר על שאר הממדים.

## Dict, Counter, ChainMap ו-OrderedDict

- **`Dict`** משתמש במפתחות מחרוזת. השתמשו ב-`with_key(key, value)` וב-
  `without_key(key)` כדי לערוך אותו, ב-`get(key)` למפתחות שעשויים להיות חסרים
  (`settings.get("theme").unwrap(Data("light"))`), וב-`decode<T>` כדי להמיר
  `Data` בלתי מובנה לערך מוקלד:

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`** מקבל רשימת מחרוזות, מחרוזת (הנספרת לפי תווים), או מילון של
  ספירות מסומנות. `Counter.count` מחזיר `0` עבור מפתחות חסרים; `Counter.update`
  ו-`Counter.subtract` מחזירים מילונים חדשים; `Counter.total` כולל ספירות
  שליליות; `Counter.elements` חוזר על מפתחות עם ספירות חיוביות;
  `Counter.most_common` מחזיר רשומות `{key, count}` (תוך שבירת שוויון לפי סדר
  המפתחות במילון):

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`** מחפש ברשימת מילונים מהראשון לאחרון (`ChainMap.get`,
  `ChainMap.flatten`). השתמשו ב-`appendleft` כדי להוסיף שכבה בעדיפות גבוהה
  יותר.
- **`OrderedDict`** שומר על `keys` ו-`entries` בסדר ההכנסה, עם
  `OrderedDict.get`, `set`, `remove` ו-`move_to_end(last=false)` כדי להעביר
  מפתח להתחלה.
