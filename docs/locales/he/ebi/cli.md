# CLI

[מתקין שורת הפקודה לשולחן העבודה](../editor/cli.md) מוסיף גם את `ebi` וגם את
`shrimply`. הריצו את כלי Ebi ישירות באמצעות `ebi` או דרך `shrimply ebi`.
גם הקובץ הבינארי העצמאי `ebi` תומך בכלים אלה.

```console
$ shrimply ebi check scene.ebi
$ shrimply ebi watch scene.ebi --output preview.png
$ shrimply ebi render scene.ebi --time 500ms --output frame.png
$ shrimply ebi render deck.ebi --page 2 --output slide-02.png
$ shrimply ebi pages deck.ebi --output slides/
$ shrimply ebi video scene.ebi --output animation.mp4
```

## סקריפטים והפעלות אינטראקטיביות

`ebi run FILE` מדפיס את הערך של הביטוי האחרון או של פקודת `return` מפורשת.
כניסה ללא תוצאה מדפיסה `()`. השתמשו ב־`ebi run -` עבור קלט תקני (stdin), או
ב־`--json` לקבלת תוצאה מובנית.

```console
$ printf 'let price = 12\nprice * 3\n' | ebi run -
36
$ ebi repl
```

בפקודת ההזנה של Ebi, הזינו ביטויים או הגדירו פונקציות.

```ebi-repl
> let price = 12
> fn triple(value: Number): Number {
...     return value * 3
... }
> triple(price)
36
```

ב־REPL, לחצו Tab כדי להשלים שמות, איברים וארגומנטים בעלי שם של Ebi. השתמשו
במקשי החצים כדי לערוך את השורה או לשחזר מהיסטוריית ההפעלה. בלוקים וקריאות
פתוחים ממשיכים בהזנת `...`. Ctrl-C מנקה את הקלט הנוכחי, `.reset` מנקה את
ההגדרות של ההפעלה, ו־Ctrl-D או `.exit` סוגרים את ההפעלה. ייבואים ונכסים
נפתרים מהתיקייה הנוכחית עבור stdin וה־REPL, ומתיקיית הסקריפט עבור
`ebi run FILE`. שתי פקודות המשנה פועלות גם תחת `shrimply ebi`.

## פקודות משנה

* `lint`: מנתח תחבירית ובודק טיפוסים בקובץ הכניסה ובייבואים שלו, ומדווח על
  אזהרות ביצועים סטטיות מבלי לטעון נכסי נתונים או לבנות פריימים.
* `check`: מעריך ערכים באופן מלא, מאמת חוזים חזותיים וכופה בדיקות גאומטריה
  מקומיות.
* `fmt FILE`: מדפיס קוד מקור מפורמט בצורה קנונית מבלי להעריך אותו. השתמשו
  ב־`--check` כדי לצאת עם קוד 1 אם נדרשים שינויים, ב־`--write` כדי לעדכן
  במקום באופן אטומי, או ב־`-` עבור stdin. דגלי פריסה: `--indent-width 2`,
  `--line-width 80`, `--tabs`. שלבו `lint`/`check --check-format` עם
  `--deny-warnings` כדי לאכוף עיצוב קוד (קוד `F101`).
* `duration`: מחשב את משך ציר הזמן המדויק ללא רינדור. מדווח `forever` (יחד
  עם התחילית הסופית) עבור אנימציות בלתי מוגבלות מפורשות.
* `inspect`: מייצא תלויות מקור, קלטים משוקפים, טיפוסים וסמלים פתורים, פריסת
  זמן, ראיות אימות ואבחונים בפורמט JSON.
* `render` / `pages` / `video` / `watch`: רנדרו פריים בודד (`--time`, `--frame`, או `--page` מבוסס 1), רנדרו כל עמוד מצגת לתיקיית פלט (`pages --output DIR`), ייצאו וידאו H.264 MP4, או עקבו אחר שינויים במערכת הקבצים ורנדרו מחדש אוטומטית. ייצוא וידאו דורש `--duration` סופי עבור סצנות ללא סוף מוגדר.
* `profile`: מודד מעברי הכנה ופריימים קרים/חמים מבלי לבצע רסטריזציה או קידוד
  של קובצי PNG.

התקנת שולחן העבודה שולחת פריימי GPU אל מקודד ה־H.264 של המערכת הן עם
`ebi video` והן עם `shrimply ebi video`. קובץ ההרצה העצמאי שנבנה בנפרד מקבל
`--ffmpeg PATH` ומזרים RGBA אל קובץ ההרצה הנבחר של FFmpeg.

## דריסת קלטים משוקפים

העבירו ערכי JSON בעלי טיפוס אל קלטים של `reflect(...)` באמצעות `--set`. שמרו
את הדוגמה הזו בשם `scene.ebi`.

```ebi
let seconds = reflect(2)
wait(seconds * 1s)
```

```console
$ shrimply ebi check scene.ebi --set scene.ebi::seconds=4
```

## ברירות מחדל, דגלים וקודי יציאה

* ברירות מחדל: `1920×1080`, `30` FPS ו־`96` DPI (ניתן לדרוס באמצעות
  `--width`, `--height`, `--fps`, `--dpi`).
* `--progress` פולט התקדמות JSON לפי שלב אל stderr מבלי לשנות את stdout.
* `--warn-operations N` ו־`--warn-prepare-ms N` מתאימים את ספי האזהרה (אינם
  מגבלות ריצה).
* קוד יציאה: `0` להצלחה, `1` לשגיאות אימות/הערכה או אזהרות שנדחו על־ידי
  `--deny-warnings`, ו־`2` לארגומנטים לא תקינים.
