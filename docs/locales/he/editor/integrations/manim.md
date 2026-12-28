# Manim

Shrimply יכול לשלב סצנת [3b1b Manim](https://github.com/3b1b/manim) על ציר הזמן. הסצנה מרונדרת בגודל הקנבס ובקצב הפריימים של הפרויקט, עם רקע שקוף.

קבצי Manim דורשים אישור לפני שהם רצים. ראו [אמון במקורות](../integrations.md#source-trust).

סצנות Manim עובדות רק בפרויקטים שולחניים מקומיים ואינן תואמות לפרויקטים משותפים של [Project Server](../../servers/project-server.md) או ל-[עורך האינטרנט](../web.md). מכיוון ש-Manim מריץ Python ישירות מול קבצים מקומיים ועשוי לייבא מודולים סמוכים או נכסים חיצוניים, רנדרו סצנות Manim לקובצי מדיה לפני הוספתן לפרויקט משותף.

## יצירת סצנה

Shrimply משתמש בגרסה מקובעת של ManimGL. ב-Windows וב-Flatpak, בפעם הראשונה שתפתחו סצנת Manim, Shrimply מוריד את סביבת Manim ושומר אותה במטמון לשימוש לא מקוון. ב-Windows נעשה שימוש ב-`uv` ממשתנה הסביבה `UV` או מה-`PATH` שלכם כאשר הוא זמין. אחרת, Shrimply מוריד ומאמת את `uv.exe` ושומר אותו ב-`%LOCALAPPDATA%\Shrimply\uv`.

קובצי סצנות מייבאים את `manimlib` ומגדירים לפחות תת-מחלקה אחת של `Scene`.

```python
from manimlib import *


class HelloShrimply(Scene):
    def construct(self):
        square = Square()
        circle = Circle()
        circle.set_fill(BLUE, opacity=0.5)

        self.play(ShowCreation(square))
        self.wait()
        self.play(ReplacementTransform(square, circle))
        self.wait()
```

קריאות `play` ו-`wait` של הסצנה קובעות את משך הזמן שלה. Shrimply מעדכן את הפריט בציר הזמן למשך זה לאחר שהסצנה נטענת. סצנה ללא קריאות `play` או `wait` הופכת לפריים סטילס יחיד.

## ייבוא ועריכת סצנה

ייבאו את קובץ ה-`.py` לערוץ וידאו באמצעות **ייבוא מדיה…**, או גררו אותו אל ציר הזמן. בחרו את הפריט כדי לפתוח את פקדי ה-Manim שלו במפקח.

אם הקובץ מגדיר כמה מחלקות סצנה, בחרו אחת באמצעות הפקד **סצנה**. החלפת הסצנה מנקה את ערכי הפרמטרים מהסצנה שנבחרה קודם לכן. **החלקת קצוות** מחליקה קצוות אך נמשכת זמן רב יותר.

לאחר עריכת קוד ה-Python, לחצו על כפתור הטעינה מחדש במפקח של Manim כדי לבנות מחדש את הסצנה ולרענן את רשימת הסצנות והפרמטרים שלה. שגיאות Python מופיעות באותו בוחן.

## חשיפת פרמטרים במפקח

`shrimply_manim` הופך ערכי Python לפקדים במפקח. כל קריאה מחזירה את הערך שהוגדר ב-Shrimply, או את ברירת המחדל אם לא הוגדר ערך. Shrimply מספק את `shrimply_manim` בזמן טעינת הסצנה. הוא אינו חלק מהגרסה המקורית של Manim.

קראו לפונקציות בתוך `construct` כדי שכל סצנה תחשוף רק את הפקדים שלה:

```python
from fractions import Fraction

from manimlib import *
from shrimply_manim import use_color, use_fraction, use_float, use_option


class ReflectedScene(Scene):
    def construct(self):
        radius = use_float(
            1.0,
            min=0.25,
            max=3.0,
            step=0.25,
            key="radius",
            label="Radius",
        )
        color = use_color("blue3", key="color", label="Color")
        entrance = use_option(
            ["Draw", "Fade"],
            key="entrance",
            label="Entrance",
        )
        hold = use_fraction(
            Fraction(1, 2),
            key="hold",
            label="Hold time",
        )

        circle = Circle(radius=radius)
        circle.set_fill(color, opacity=0.5)
        if entrance == "Draw":
            self.play(ShowCreation(circle))
        else:
            self.play(FadeIn(circle))
        self.wait(hold)
```

### פקדים זמינים

| פונקציה | פקד במפקח | אפשרויות שימושיות |
| --- | --- | --- |
| `use_int(default=0)` | שדה מספר שלם | `min`, `max` ו-`step` חיובי |
| `use_float(default=0.0)` | שדה עשרוני | `min`, `max` ו-`step` חיובי |
| `use_fraction(default=Fraction(0))` | שדה עשרוני מדויק | לשימוש עבור משכי זמן וערכים אחרים שצריכים להישאר מדויקים |
| `use_color(default="blue3")` | בוחר צבע | ערך `#RRGGBB` או צבע Adwaita מ-`blue1` עד `blue5`, ובאופן דומה עבור green, yellow, orange, red, purple, brown, light ו-dark |
| `use_option(options, default=None)` | תפריט בחירה | רצף לא ריק של מחרוזות ייחודיות; הראשונה היא ברירת המחדל כאשר `default` מושמט |
| `use_bool(default=False)` | מתג | `True` או `False` |
| `use_string(default="")` | שדה טקסט בן שורה אחת | כל מחרוזת |

כל פונקציה מקבלת גם ארגומנטים בעלי מילת מפתח בלבד `key` ו-`label`. `label` הוא השם המוצג במפקח. `key` הוא המזהה היציב שמשמש לשמירת הערך בפרויקט.

### הנחיות לפרמטרים

* תנו לכל פרמטר `key` מפורש וייחודי. מפתח שנוצר אוטומטית עוקב אחר סדר הקריאות, כך שהוספה או הזזה של פרמטר עלולה לשייך ערך שמור לפקד הלא נכון.
* שמרו על הקריאות בלתי מותנות ובסדר יציב, כדי שהמפקח יישאר במקומו כאשר פרמטר אחר משתנה.
* התייחסו לסוג של מפתח כקבוע. אם הסוג משתנה, בחרו מפתח חדש או אפסו את הפרמטר במפקח.
* פרמטר ברמת המודול, כולל אחד במודול אח שהסצנה מייבאת, מופיע בכל סצנה בקובץ. ערכים ייחודיים לסצנה שייכים בתוך `construct`.
