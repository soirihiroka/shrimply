# צורות ואייקונים

השתמשו ב-`Path` כדי לצייר קווים, קשתות, מעגלים וצורות סגורות. כל מקטע מתחיל בנקודת הסיום של המקטע הקודם. קו מציין את נקודת הסיום שלו באמצעות `to`. קשת מציינת את ה-`center` וה-`sweep` שלה. המרחק מהנקודה הנוכחית למרכז קובע את הרדיוס. זוויות חיוביות נעות עם כיוון השעון, זוויות שליליות נגד כיוון השעון, ו-360 מעלות יוצרות מעגל שלם.

```ebi-demo-open
Path(start = [-52pt, -24pt], segments = [
    {to = [0pt, -24pt]},
    {center = [0pt, 0pt], sweep = 90deg},
    {to = [24pt, 32pt]},
], width = 6pt, cap = "round", fill = Color("blue2"))

Path(position = [95pt, 0pt], start = [24pt, 0pt],
    segments = [{center = [0pt, 0pt], sweep = 360deg}],
    closed = true, fill = Color("purple3"))
```

נתיב פתוח משתמש כברירת מחדל בקו מתאר בעובי 1pt. הגדירו `width` כדי לשנות זאת. נתיב סגור מחבר את הנקודה הראשונה והאחרונה שלו וממלא את השטח התחום, אלא אם הוגדר עובי לקו המתאר. `cap` מקבל `"butt"` (ברירת מחדל), `"round"` או `"square"`. `join` מקבל `"round"` (ברירת מחדל), `"bevel"` או `"miter"`.

השתמשו ב-[צבעים ומעברי צבע](../types/colors.md) עבור המילוי וב-[שיטות אנימציה](../animation.md#animation-methods) כדי להזיז או לחשוף נתיבים. השתמשו ב-`Box` לאלמנטים מלבניים שזקוקים גם לפריסה או לפינות מעוגלות.

## אייקונים

השתמשו ב-`Icon` כדי לצייר מתוך ערכת אייקונים מובנית. השתמשו ב-`fill` או במאפייני עזר של מעברי צבע כדי לצבוע את האיור, כולל קווי המתאר שלו. אייקונים הם נתיבים וקטוריים והם משנים קנה מידה יחד עם הסצנה.

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | ערכת איורים | `variant` |
| --- | --- | --- |
| `adw` (ברירת מחדל) | Adwaita ו-GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular` (ברירת מחדל), `filled`, `light` |
| `material` | Google Material Symbols | `outlined` (ברירת מחדל), `rounded`, `sharp`, `outlined-filled`, `rounded-filled`, `sharp-filled` |

שמות Adwaita מקבלים את הסיומת האופציונלית `-symbolic`. Fluent ו-Material משתמשים בשמות כגון `mail`, `arrow_left` ו-`calendar_month`. הזמינות משתנה בהתאם לאייקון ולווריאנט. ה-API תומך באיורים מבוססי נתיבים, ומדווח על שגיאה עבור אייקונים הדורשים תמונות מוטבעות או אפקטי SVG.

אייקון מקבל כברירת מחדל את גודל המקור שלו. הגדירו `width` או `height` כדי לשנות את גודלו באופן פרופורציונלי. אם שניהם מוגדרים, האיור ממורכז בתוך המסגרת ושומר על יחס הגובה-רוחב שלו. אייקונים מקבלים את מאפייני הפריסה והאנימציה הרגילים של אלמנטים, כולל אטימות, סיבוב וקנה מידה. ניתן גם לקרוא ל-`Icon("search", set = "material", width = 24pt, fill = Color("blue2"))`.
