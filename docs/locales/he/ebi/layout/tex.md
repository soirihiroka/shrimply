# מתמטיקה

`Tex` סודר כתיב מתמטי בתוך [Box](../layout.md) באמצעות [RaTeX](https://github.com/erweixin/RaTeX) עם [תחביר KaTeX](https://katex.org/docs/supported).

```ebi-demo-open
let equation = <Tex font_size={24pt} x_align={Align.Center} y_align={Align.Center}>
    \mathbf{A} = \begin{pmatrix} x^2 & \alpha \\ \beta & \frac{1}{2} \end{pmatrix}
</Tex>
equation.write(duration=750ms)
equation.select(part=r"\\alpha", color=Color("blue2"), duration=350ms)
wait(350ms)
equation.edit(r"\\sqrt{y_1}", part=r"\\alpha", duration=900ms)
wait(650ms)
```

## סידור דפוס וגופנים

- כתבו LaTeX רב־שורתי ישירות כגוף ה־XML של `<Tex>...</Tex>`. בעת העברת ביטוי מחרוזת, השתמשו במחרוזת גולמית (`r"..."`) כך שסוגריים מסולסלים יישארו מילוליים, והכפילו כל לוכסן אחורי של LaTeX, כמו ב־`Tex(r"\\sum_{i=1}^n i")`.
- ברירת המחדל של `Tex` היא סגנון תצוגה (`display=true`). עטפו מתמטיקה מוטמעת ב־`$...$` / `\(...\)` או העבירו `display=false`.
- `font_size` משנה את קנה המידה של הנוסחה, `color` קובע את צבע הדיו המתמטי, ו־`fill`, `padding` ויישור מגדירים את ה־`Box` העוטף.
- הגדירו `font` ל־`"math"` (ברירת מחדל), `"serif"`, `"sans-serif"` או `"monospace"`, ו־`font_weight` ל־`400` (רגיל) או `700` (מודגש) עבור גליפים ללא עיצוב מפורש. פקודות LaTeX מפורשות כגון `\mathcal{F}` ו־`\mathbb{R}` תמיד משתמשות בגופני הסמלים הייעודיים שלהן.

## בחירה ועריכה של מקטעים

- קראו ל־`equation.select(part=r"\\alpha", color=Color("blue2"))` כדי לצבוע תת־ביטוי שלם (כגון `x^2`, `\alpha` או `\frac{1}{2}`), ול־`equation.select()` כדי לנקות את ההדגשה. העבירו `occurrence=2` כדי לבחור את ההתאמה השנייה לפי סדר המקור.
- קראו ל־`equation.edit(new_formula)` כדי להחליף את הביטוי כולו, או הוסיפו `part=...` (ובאופן אופציונלי `occurrence=...`) כדי להחליף מקטע בודד. מקטעים שלא השתנו גולשים בחלקות למיקומם החדש, תוחמים משנים גודל ברציפות, הדיו החדש מופיע בהדרגה לאחר שהדיו שהוסר נעלם, וכל בחירה פעילה מתנקה אוטומטית.

## התאמת איברים בין עריכות

העבירו `matches=[{from=..., to=...}]` אל `equation.edit(...)` כדי לכוון כיצד איברים מתאימים זה לזה בין הנוסחה הישנה לחדשה. מחרוזת רגילה בוחרת את ההופעה הראשונה; `{part="x", occurrence=2}` בוחר הופעה מסוימת. מקטעים מותאמים בכל צד חייבים להיות גלויים, שלמים וזרים זה לזה:

```ebi-scene
../scenes/tex_matching.ebi
```
