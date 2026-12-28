# CLI

במחשב שולחני, בחרו **התקנה** תחת **הגדרות ← אינטגרציות ← שורת פקודה** כדי להוסיף את `shrimply` ו-`ebi` אל משתנה ה-`PATH` שלכם (פתחו מחדש את המסוף לאחר מכן). הקישור `ebi` מריץ את [ה-CLI של Ebi](../ebi/cli.md) דרך אותו קובץ הרצה.

## מציאת פקודה

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

השתמשו ב-`--project PATH` לבחירת פרויקט וב-`--dry-run` לתצוגה מקדימה של עריכות נתמכות.

## פרויקטים והפעלות פעילות

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

שתי הפקודות מחזירות `target` שתוכלו להעביר אל `--project` או להגדיר באמצעות `SHRIMPLY_PROJECT` (נתיב `.shrimplydb` מקומי או `SERVER_URL#PROJECT_UUID`). הגדירו את `SHRIMPLY_CLIP` ל-UUID של קליפ מתוך `clips list` כדי להימנע מחזרה על יעד הקליפ. דגלים מפורשים עוקפים ברירות מחדל של משתני סביבה.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

עבור פרויקט שולחני חדש, בחרו נתיב מסד נתונים שאינו בשימוש. פתחו תמונת מצב `.shrimp` קיימת כדי לייבא עותק חדש. השמיטו את `--destination` כדי להשתמש בשם קובץ שאינו בשימוש לצד תמונת המצב.

```console
$ shrimply --project demo.shrimplydb project create --name Demo
$ shrimply --project demo.shrimplydb project export --destination demo.shrimp
$ shrimply --project demo.shrimp project open --destination review.shrimplydb
$ shrimply --project review.shrimplydb project history list --grouped
$ shrimply --project review.shrimplydb project history checkout --revision 0
```

השתמשו ב-`target` המוחזר כארגומנט ה-`--project` הבא כדי לערוך את השליפה הזו. נתיב מסד נתונים בסיסי עוקב אחר ענף ברירת המחדל. פרויקטים מקומיים ומשותפים משתמשים באותן [פקודות היסטוריה](../servers/project-server.md#cli-version-history).

## רינדור פרויקט

רנדרו פרויקט `.shrimplydb` מבלי לפתוח את העורך (אם קיימת הפעלה פעילה, הרינדור משתמש בתמונת המצב הנוכחית שלה):

```console
$ shrimply render --project project.shrimplydb -o video.mp4
$ shrimply render --help
```

ייבאו תחילה [צירי זמן חיצוניים](interchange.md) ושמרו אותם כ-`.shrimplydb` בעורך. מקורות Blender ו-Manim חייבים להיות מאושרים מראש ב-**הגדרות ← מקורות מהימנים**.

## מדידת ביצועי הפעלה

- הפקודה `shrimply player performance --project project.shrimplydb` קוראת זמני ממוצע מתגלגל/P95/P99 (בננו-שניות) מהפעלת עורך פתוחה.
- הפקודה `shrimply player benchmark --project project.shrimplydb --frames 120` מודדת את עובד התצוגה המקדימה (preview worker) בלבד. היא מדווחת על תפוקה, זמני השהיה ופרופיילינג לפי שלב. הוסיפו `--replays 1` להפעלה ראשונה וחזרה אחת בקצב הפריימים של הפרויקט לפני מעברי התפוקה. השתמשו ב-`--preview-extent '[1280,720]'` כדי להגדיר את גבולות התצוגה המקדימה של העובד.
- הפקודה `shrimply player benchmark --project project.shrimplydb --editor --frames 120 --replays 1` פותחת חלון עורך נפרד, מנגנת את 120 הפריימים הראשונים פעמיים, ולאחר מכן סוגרת את החלון ומדווחת על התוצאה. העורך משתמש בגודל התצוגה המקדימה האמיתי שלו.

שני מצבי הבנצ'מרק קוראים את הפרויקט השמור. השתמשו ב-`--dry-run` כדי לאמת את הבקשה מבלי להתחיל ניגון וב-`--if-revision REVISION` כדי לדרוש גרסת תוכן ספציפית.

שמרו את חלון הבנצ'מרק גלוי והשאירו את בקרת הניגון וגודל החלון ללא שינוי. מצב העורך דורש מסד נתונים מקומי או פרויקט משותף. העורך מנגן עם הגדרות השמע, ציר הזמן והתצוגה המקדימה הרגילות שלו. ההרצה מדווחת על גבולות התצוגה המקדימה המבוקשים בפיקסלים ועל ממדי הטקסטורה של כל תמונה שהוצגה. לרינדור תצוגה מקדימה ללא גבולות יש היקף null.

כל רשומה ב-`presentations` מתאימה לפריים פרויקט מתוזמן אחד. היא מתעדת את זמני הבקשה, השלמת העובד והצגת החלון ביחס לתחילת הניגון. הצגה פירושה שהעורך שלח את חוצץ החלון אל הקומפוזיטור. נתון זה אינו מודד סריקת תצוגה פיזית (scanout).

- הערך `latency_ns` מודד מגבול הפריים המתוזמן בשעון הניגון ועד להצגה, כאשר משך הבקשה בפועל משמש כחסם תחתון.
- הערך `missed_frames` כולל פריימים מאוחרים, מדולגים ושלא הוצגו. הערך `max_consecutive_misses` נותן את הרצף הארוך ביותר.
- הערך `p95_ns` מדרג את המעבר כולו. הצגה חסרה מדורגת אחרי כל השהיה שנמדדה. אם הדבר ממקם את האחוזון ה-95 בין פריימים חסרים, התוצאה היא null.
- הערך `p95_delivery_interval_ns` מודד פערים בין תמונות עוקבות שהוצגו. שורות התזמון ב-`profile` מכסות רק את הדגימות האחרונות ביותר.
