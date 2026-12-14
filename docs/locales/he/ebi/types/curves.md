# עקומות

```ebi-demo-open
let route = Curve(keys=[
    Keyframe(time=0s, value=-138pt, interpolation="linear"),
    Keyframe(time=1s, value=0pt),
    Keyframe(time=2s, value=138pt),
    Keyframe(time=3s, value=-138pt)
])
mut position_x = -138pt
let track = <Box w-300 h-4 rounded-full bg-dark3 x_align={Align.Center} y_align={Align.Center}/>
let marker = <Box w-34 h-34 rounded-full fill="green3" position={[position_x,0pt]} x_align={Align.Center} y_align={Align.Center}/>
track
marker
animate(position_x, curve=route)
```

שנו את האינטרפולציה של פריים המפתח הראשון ל-`"hold"`. הנקודה נשארת במיקומה הראשון עד לפריים המפתח הבא. `"linear"` נע בקצב אחיד, בעוד `"bezier"` מחליק את התנועה דרך פריימי המפתח.

## ערכים מבוססי פריימי מפתח

`Curve<T>` ממפה זמן לסקלר מספרי או ל-`List` מספרית באורך קבוע.

```ebi-signature
curve.sample(time: Duration): T
curve.at(progress: Number): T
curve.duration(): Duration
```

`sample` משתמש בחותמת זמן מדויקת; `at` משתמש בהתקדמות מנורמלת בטווח 0..1.
ערכים מחוץ לטווח פריימי המפתח שומרים על נקודת הקצה הקרובה ביותר. זמנים
שליליים נכשלים.

`animate` מקבל `to=` עם משך זמן או `curve=`. עם עקומה, ברירת המחדל למשך
הזמן היא חותמת הזמן האחרונה שלה; משך זמן מפורש מתזמן אותה מחדש. לא ניתן לשלב
`ease` עם `curve`.

## ארגומנטים של Keyframe

`Keyframe(time: Duration, value: T, ...)` מחזיר רשומה המשמשת בתוך
`Curve(keys=[...])`. לכל פריימי המפתח חייבות להיות יחידות תואמות ואורכי `List`
זהים.

| ארגומנט | טיפוס / ברירת מחדל | משמעות |
| --- | --- | --- |
| `time` | `Duration`; חובה | חותמת זמן; פריים המפתח הראשון הוא אפס, והזמנים הבאים עולים ממש. |
| `value` | סקלר מספרי או `List` מספרית באורך קבוע; חובה | הערך בפריים המפתח. |
| `interpolation` | `"bezier"` (ברירת מחדל), `"linear"`, `"hold"` | כיצד פריים מפתח זה מתחבר לבא אחריו. |
| `tangents` | `"auto_clamped"` (ברירת מחדל), `"auto"`, `"manual"` | ידיות אוטומטיות עם/בלי הגבלת חריגת יתר (overshoot), או ידיות ידניות. |
| `handle_in` / `handle_out` | אופציונלי `{time: Duration, value: T}` | היסטים מפריים מפתח זה; זמן נכנס הוא אי-חיובי, וזמן יוצא הוא אי-שלילי. |

שקפו (reflect) את רשימת פריימי המפתח כדי לערוך אותה ב-Shrimply. עקומות
מאפשרות 2–4096 פריימי מפתח, עד 256 ערוצים ו-65,536 רכיבי פריים-מפתח/ערוץ;
משך זמן סופי הוא עד שעתיים. ידיות חייבות להישאר מסודרות בתוך כל מקטע.

## מסלולים גאומטריים

`Curve(points=[[0,0], [10,20], [30,20]])` מגדיר מסלול ללא שעון. `at(progress)`
דוגם מרחק לאורכו; `direction(progress)` מחזיר את המשיק שלו. הנפישו ערך התקדמות
סקלרי כדי לשלוט במהירות התנועה. הפעולות המתוזמנות `sample`, `duration` ו-
`animate(curve=...)` דורשות פריימי מפתח.

העבירו מסלול דו-ממדי כיעד של `move_to`. הנקודה הראשונה והאחרונה שלו קובעות את
מיקומי ההתחלה והסיום של האלמנט. השתמשו בשתי קואורדינטות `pt` או בשני אחוזים
בכל נקודה, עם אותן יחידות לכל האורך.

```ebi
let arc = Curve(points=[[-120pt, 80pt], [0pt, -75pt], [120pt, 80pt]])
marker.move_to(arc, duration=800ms)
```

מסלולים גאומטריים משתמשים בתזמון ליניארי כברירת מחדל ומקבלים `ease=`. מסלולים
מבוססי פריימי מפתח משתמשים בחותמות הזמן ובידיות ההחלקה שלהם. הגדירו
`duration=` כדי לתזמן אותם מחדש.
