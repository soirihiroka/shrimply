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

שתי הפקודות מחזירות `target` שניתן להעביר ל-`--project` או להגדיר באמצעות `SHRIMPLY_PROJECT` (נתיב `.shrimp` מקומי או `SERVER_URL#PROJECT_UUID`). הגדירו `SHRIMPLY_CLIP` למזהה UUID של קליפ מתוך `clips list` כדי להימנע מחזרה על יעד הקליפ. דגלים מפורשים גוברים על ברירות מחדל ממשתני סביבה.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## רינדור פרויקט

רנדרו פרויקט `.shrimp` מבלי לפתוח את העורך (אם קיימת הפעלה פעילה, הרינדור משתמש בתמונת המצב הנוכחית שלה):

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

ייבאו [צירי זמן חיצוניים](interchange.md) ושמרו אותם תחילה כ-`.shrimp` בעורך. מקורות Blender ו-Manim חייבים להיות מאושרים מראש ב-**הגדרות ← מקורות מהימנים**.

## מדידת ביצועי הפעלה

- `shrimply player performance --project project.shrimp` קורא זמני ממוצע נע, P95 ו-P99 (בננו-שניות) מתוך הפעלת עורך פתוחה.
- `shrimply player benchmark --project project.shrimp --frames 120` מריץ מעברים קרים וחמים ללא ממשק גרפי על עובד התצוגה המקדימה הטבעי, ומדווח על תפוקה, זמני השהיה ופרופיל ביצועים לפי שלבים.
