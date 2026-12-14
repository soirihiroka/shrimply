# כיצד הוא עובד

`shrimply-project-server` מארח פרויקטים משותפים של Shrimply, היסטוריית מהדורות, מדיה מבוססת-תוכן (content-addressed) והפעלות לכידה חיה מעל gRPC על גבי HTTP/2 (פרוטוקול 6, פורט ברירת מחדל `27486`).

- **`GET /v1`** מדווח על גרסת הפרוטוקול, גרסת הבנייה, מהדורת ה-Git ושם השרת עבור בדיקות תאימות לפני ההתחברות.
- **גילוי ברשת מקומית (LAN)** מפרסם את `_shrimply._tcp.local.` באמצעות DNS-SD על כתובות שאינן loopback, אלא אם `SHRIMPLY_PROJECT_SERVER_DISCOVERY=0`.
- **אחסון** שומר מטא-נתונים, מהדורות וקובצי טקסט מוטמעים במסד נתונים SQLite אחד, ומדיה בינארית ללא כפילויות ב-`<database>.blobs/<sha256>` (העלאות בחלקים הניתנות לחידוש, קריאות בטווחי בתים ושיאי גלי קול משותפים). **ניקוי מטמון** מסיר מדיה ונכסי Ebi מקומיים שהורדו.

## פרויקטים משותפים

בחרו את [שרת הפרויקטים](install.md) שלכם תחת **מיקום** בעת יצירת פרויקט, או פתחו פרויקט משותף קיים מהמשגר. שותפים לעבודה שומרים על ראשי הפעלה ובחירות נפרדים; עריכות שאינן חופפות מתמזגות אל המהדורה האחרונה, בעוד עריכות פעילות דורשות חיבור לשרת.

השתמשו ב-**שמירה בשם** כדי לייצא קובץ `.shrimp` מקומי ותיקיית `.media` סמוכה (העבירו את שניהם יחד). רנדרו מקורות Blender ו-Manim למדיה לפני ייבואם לפרויקט משותף. השרת גם מעביר זרמי לכידה חיה משותפים והקלטות מרוחקות בין מארחים מחוברים על פי דרישה.

## היסטוריית גרסאות

כל עריכה שמתפרסמת יוצרת מהדורה חדשה. שדרגו את Shrimply ואת שרת הפרויקטים יחד. פנו אל פרויקט משותף ב-CLI באמצעות `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

הסירו את `--dry-run` כדי לפרסם את המהדורה המשוחזרת כראש (head) חדש (`--expected-head` דוחה את השחזור אם הגיעו עריכות חדשות יותר).

## קובצי טקסט בפרויקט

פרויקטים יכולים להטמיע סקריפטים ונתוני טקסט תחת נתיבים תלויי רישיות (עד 512 קבצים, 256 KiB לכל קובץ, 2 MiB בסך הכול). בדיקות תקציר (digest) מונעות מכתיבות מיושנות לדרוס עריכות מקבילות:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

סקריפטים מוטמעים של Ebi פותרים ייבואים יחסיים בתוך עץ הקבצים של הפרויקט; נכסי HTTP מרוחקים שנטענים על ידי סקריפט Ebi משותף מקובעים בשרת עבור כל השותפים.
