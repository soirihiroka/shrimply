# Ebi Presenter

פתחו מצגת שקופיות דו-ממדית סופית ישירות באמצעות `ebi-presenter deck.ebi`.

* הניגון מתחיל עם הפתיחה ונעצר בנקודת העצירה `page()` הראשונה.
* <kbd>Right</kbd>, <kbd>Page Down</kbd> או <kbd>Space</kbd> מקדמים לנקודת העצירה הבאה.
* <kbd>Left</kbd> או <kbd>Page Up</kbd> קופצים חזרה לנקודת העצירה הקודמת (או חוזרים לנקודת העצירה האחרונה שהושגה במהלך מעבר).
* <kbd>F11</kbd> מפעיל/מכבה מסך מלא; <kbd>Escape</kbd> יוצא ממסך מלא.

מקמו `page()` ברצף האנימציה החיצוני בכל מקום שבו הניגון צריך להשהות. המציג עוצר גם בסוף כל אנימציה שלאחר ה-`page()` האחרון. רינדור Ebi רגיל מתייחס ל-`page()` כבעל משך אפס. השתמשו ב-`wait(duration)` להשהיות מתוזמנות. שכבות נשמרות בין עמודים, לכן הסתירו או הנפישו החוצה אלמנטים קודמים בעת המעבר קדימה.

```ebi
let first = <Text font_size={64pt}>First page</Text>
first
page()
first.shift([-120%, 0%], duration=0s)
let second = <Text font_size={64pt}>Second page</Text>
second
page()
second.shift([-120%, 0%], duration=300ms)
let third = <Text font_size={64pt}>Third page</Text>
third
page()
```

## ארכיוני גרסאות

תגים המתחילים ב-`ebi-presenter-v` מפרסמים ארכיוני גרסאות ב-GitHub Releases:

* **Linux (x86_64)** מיועד ל-Ubuntu 26.04 עם Vulkan ו-Wayland או X11.
* **macOS (Apple Silicon)**: כולל ספריות מקומיות בתיקייה `lib/`; שמרו תיקייה זו לצד קובץ ההרצה.
