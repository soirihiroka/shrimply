# Tex

`Tex` מסדר נוסחאות מתמטיות בתוך Box. הוא משתמש ב-[RaTeX](https://github.com/erweixin/RaTeX)
ותומך ב-[תחביר KaTeX](https://katex.org/docs/supported).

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

השתמשו בגוף תגית מילולי עבור נוסחאות מרובות שורות. במחרוזות Ebi, הוסיפו את
הקידומת `r` כדי לשמור על סוגריים מסולסלים וכתבו שני לוכסנים הפוכים עבור כל
לוכסן הפוך של LaTeX, כמו ב-`Tex(r"\\sum_{i=1}^n i")`. Ebi משתמש בסגנון תצוגה
(display style) כברירת מחדל. סימני דולר בודדים או `\(…\)` בוחרים בסגנון
מוטבע (inline style). השתמשו ב-`display=false` כדי להגדיר סגנון מוטבע במפורש.
`font_size` קובע את גודל הנוסחה, `color` קובע את צבע הדיו שלה, ו-`fill` קובע
את הרקע של ה-Box. אפשרויות Box כגון ריפוד ויישור חלות על הנוסחה כולה.

הגדירו `font` ל-`"math"` (ברירת המחדל), `"serif"`, `"sans-serif"` או `"monospace"`.
`font_weight` בוחר את המשקל המובנה הקרוב ביותר, עם `400` לרגיל ו-`700` למודגש.
הגדרות אלו חלות על תווים מתמטיים ללא סגנון מפורש. סמלים שאינם מכוסים משתמשים
בגופן המתמטי התקני שלהם, ולגופן ה-monospace המובנה יש משקל אחד בלבד.
השתמשו בפקודות כגון `\mathcal{F}` ו-`\mathbb{R}` כדי לעצב סמלים בודדים.

השתמשו ב-`.select(part=...)` כדי להדגיש מקטע מתמטי וב-`.select()` כדי לנקות
את ההדגשה. העבירו ל-`.edit(...)` נוסחה חדשה כדי להחליף את כולה, או הוסיפו
`part=` כדי להחליף מקטע אחד. `occurrence=2` מכוון למופע התואם השני בסדר המקור.
בחרו מקטע שלם, כגון `x^2`, `\alpha` או `\frac{1}{2}`. עריכות שומרות מקטעים
שלא השתנו יחד בזמן שהמשוואה מסתדרת מחדש. תוחמים (delimiters) משנים את גודלם
בהתאם לנוסחה, והדיו החדש מתפוגג פנימה לאחר שהדיו הישן מתפוגג החוצה. עריכה
מנקה את הבחירה.
