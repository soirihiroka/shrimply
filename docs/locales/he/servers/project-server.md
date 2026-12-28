# שרת פרויקטים

ארחו פרויקטים משותפים של Shrimply, היסטוריית מהדורות, מדיה מסונכרנת והפעלות
לכידה בזמן אמת על מחשב מקומי או מרוחק (פורט ברירת מחדל `27486`).

## הרצה עם Docker Compose

צרו את הקובץ `project-server.env` עם פרטי התחברות (חשבון זה ניגש לכל
הפרויקטים בשרת):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

שמרו את `compose.yaml` לצד `project-server.env` והפעילו את המכולה באמצעות
`docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

תצורה זו מאזינה בכתובת `127.0.0.1:27486` לגישה מקומית או מאחורי פרוקסי הפוך.
לגישה ישירה ברשת המקומית (LAN) עם גילוי DNS-SD אוטומטי, החליפו את `ports`
ב-`network_mode: host` והגדירו `SHRIMPLY_PROJECT_SERVER_NAME` כדי ש-Docker לא
יפרסם את מזהה המכולה.

## חיבור Shrimply

1. פתחו את **הגדרות ← שרתים ← שרתי פרויקטים**, הוסיפו את כתובת ה-URL של השרת
   (כגון `http://127.0.0.1:27486`) והתחברו, או הריצו `shrimply project login`
   דרך [שורת הפקודה (CLI)](../editor/cli.md). שמות מארחים ללא סכימה מנסים תחילה
   HTTPS ולאחר מכן HTTP בפורט `27486`.
2. בחרו את השרת תחת **מיקום** בעת יצירת פרויקט חדש, או פתחו פרויקט משותף קיים
   מתוך המסך הראשי.

מאחורי פרוקסי הפוך, סיימו את הצפנת HTTPS והעבירו את `GET /v1`, את
`/shrimply.project.v4.ProjectSignIn/*` ואת
`/shrimply.project.v4.ProjectService/*` על גבי HTTP/2 לא מוצפן, תוך הסרת כל
קידומת נתיב ב-URL.

## פרויקטים משותפים והיסטוריית גרסאות

מסדי נתונים שולחניים ופרויקטים משותפים משתמשים באותו גרף היסטוריה. פתחו את **הגדרות פרויקט ← היסטוריה** בעורך או את **מאפיינים ← היסטוריה** במשגר. הגרף מציג את כל הענפים, כשהגרסה החדשה ביותר ראשונה. כל נקודה היא גרסה. עקבו אחר קו צבעוני כלפי מטה כדי לראות היכן התחיל ענף. **HEAD** מסמן את הענף הפתוח וכוכב מסמן את ענף ברירת המחדל.

בחרו גרסה כדי לראות את תיאורה ואת השינויים מאז גרסת האב שלה מתחת לגרף. כל מאפיין שנערך מציג את הערכים הישן והחדש יחד, לדוגמה **רוחב הקנבס** 1920 → 1080. בחרו ענף או נקודת ביקורת בסרגל הצד כדי לקפוץ אליהם. לחצו לחיצה ימנית על שורה או פתחו את התפריט **⋮** כדי לעבוד עם גרסה זו. **השוואה מכאן** משתמש בגרסה הנבחרת כנקודת ההתחלה עד שתפסיקו להשוות.

השתמשו בחיצים כדי להרחיב או לכווץ עריכות. נקודת התפצלות נשארת גלויה גם כשהקבוצה שלה מכווצת. הגרף מציג עריכות בירושה פעם אחת, בענף שבו הן בוצעו.

- **תצוגה מקדימה** פותח עותק לקריאה בלבד בחלון שולחני נפרד.
- **מעבר לגרסה** פותח עותק הניתן לעריכה של כל גרסה. השינוי הראשון שתשמרו יוצר ענף בגרסה זו. סגירה ללא עריכה אינה משאירה ענף חדש.
- בחרו גרסה כדי לפתוח את הענף שלה, לשנות את שמו או **הגדר כברירת מחדל**. שינוי ברירת המחדל משפיע על פתיחות עתידיות. עורכים שכבר עובדים על ענף נשארים עליו.
- **צור נקודת ביקורת…** נותן לגרסה כותרת ותיאור אופציונלי. נקודת ביקורת מקבצת כל עריכה מאז נקודת הביקורת הקודמת, כולל עבודה של שותפים. עריכות מאוחרות יותר יוצרות קבוצה בקצה הענף. הרחיבו כל קבוצה כדי להשוות, לשלוף גרסה או ליצור נקודת ביקורת על עריכה בודדת. ההרחבה היא מקומית לתצוגה שלכם.
- נקודת ביקורת מופיעה בכל ענף שכולל את הגרסה שלה. לדוגמה, הוספת נקודת ביקורת בגרסה 20 בין נקודות ביקורת בגרסאות 10 ו-30 מפצלת את הקבוצה ל-11–20 ו-21–30 בהיסטוריה ליניארית. הסרתה מאחדת מחדש את הקבוצות. כל גרסה נשארת זמינה.

שותפים על אותו ענף שומרים על סמני ניגון ובחירות עצמאיים. Shrimply מחיל אוטומטית עריכות תואמות על הגרסה העדכנית ביותר. אם עריכות מקבילות מתנגשות, **שמור כענף חדש** שומר את הטיוטה שלכם בענף נפרד ופותח אותו. **טען ענף מחדש** מבקש אישור לפני החלפת הטיוטה שלכם בגרסה המשותפת. עריכה פעילה דורשת חיבור לשרת. לכל גרסה יש לכל היותר גרסת אב אחת. אין מיזוג בין ענפים.

- **שמור בשם…** שומר את הגרסה המשותפת הנוכחית כפרויקט `.shrimplydb` מקומי חדש או כתמונת מצב `.shrimp`. היסטוריית השרת נשארת בשרת. שמרו את תיקיית `.media` הסמוכה יחד עם הקובץ השמור.
- סצנות [Blender](../editor/integrations/blender.md) ו-[Manim](../editor/integrations/manim.md) נתמכות בפרויקטים שולחניים מקומיים בלבד—הן מריצות כלים מקומיים חיצוניים ומסתמכות על ייבוא מקומי או נכסים חיצוניים שאינם נארזים בשרת. רנדרו אותן לקובצי מדיה לפני הוספתן לפרויקט משותף.
- **הגדרות ← מטמון ← נקה** מסיר מדיה שהורדה מקומית ונכסי Ebi מרוחקים שהוצמדו מבלי להשפיע על האחסון בשרת.

### היסטוריית גרסאות ב-CLI

שדרגו את Shrimply ואת שרת הפרויקטים יחד. פנו לפרויקט משותף ב-CLI באמצעות `SERVER_URL#PROJECT_UUID` כדי לעקוב אחר ענף ברירת המחדל הנוכחי שלו.

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history branches
shrimply --project "$shared_project" project history list --grouped
shrimply --project "$shared_project" project history checkout --revision 8
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history checkpoint --revision 12 --name 'Review cut' --description 'Trimmed the opening scene'
shrimply --project "$shared_project" --dry-run project history remove-checkpoint --revision 12
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

השתמשו ב-`target` המוחזר מ-`checkout` או מ-`branches` כארגומנט ה-`--project` הבא כדי להישאר באותו ענף. כל `checkout` יוצר יעד חדש בכל פעם. השתמשו שוב באותו יעד כדי להמשיך לערוך אותו. השתמשו ב-`project history rename-branch --branch UUID --name NAME` וב-`project history make-default --branch UUID` עם מזהה הענף מתוך `branches`. השמיטו את `--grouped` כדי להציג כל עריכה.

השמיטו את `--dry-run` ב-`restore` כדי לפרסם את הגרסה המשוחזרת כ-head חדש (`--expected-head` מבטל את הפעולה אם עריכות חדשות יותר נחתו בינתיים).

### קובצי טקסט מוטמעים בפרויקט

פרויקטים יכולים להטמיע סקריפטים ונתוני טקסט תחת נתיבים תלויי רישיות:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

סקריפטים מוטמעים של Ebi פותרים ייבוא יחסי בתוך עץ הקבצים של הפרויקט, ונכסי
HTTP מרוחקים שנמשכים על ידי סקריפט Ebi משותף מקובעים בשרת עבור כל השותפים.

## אחסון, תצורה ושדרוגים

הקונטיינר מאחסן את `/data/projects.sqlite` לצד `/data/projects.sqlite.blobs/`. כדי לבצע bind-mount לתיקיות מארח במקום volume בעל שם, הפכו אותן לניתנות לכתיבה על ידי UID/GID `10001` (לדוגמה, `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) ועגנו אותן ב-`/data`. עצרו את השרת לפני גיבוי או העברה של שני הנתיבים יחד.

שדרגו את העורך והשרת יחד עבור פרוטוקול פרויקט 7. גבו את שני הנתיבים לפני ההפעלה הראשונה. השדרוג ממקם גרסאות קיימות ב-**Main**, שומר על המזהים שלהן והופך שמות גרסאות קיימים לנקודות ביקורת. כדי לחזור אחורה, שחזרו יחד את מסד הנתונים וה-blobs מלפני השדרוג.

### משתני סביבה ושורת פקודה

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

ברירת המחדל של `LISTEN_ADDRESS` היא `0.0.0.0:27486`; ברירת המחדל של
`DATABASE_PATH` ב-Docker היא `/data/projects.sqlite` (`--version` ו-`--build-info`
מדפיסים מטא-נתוני גרסה ויוצאים).

| משתנה | חובה | ברירת מחדל | תיאור |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | כן | ללא | שם משתמש לכניסה (לא ריק, ללא `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | כן | ללא | סיסמה לכניסה (לא ריקה). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | לא | שם המארח | שם תצוגה לקטלוג ולגילוי LAN (עד 80 תווים). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | לא | פעיל (לא loopback) | הגדירו `0` כדי להשבית גילוי DNS-SD ב-LAN (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | לא | כבוי | נתיב Unix socket מ-`packaging/project-server-maintenance.py` להפעלה מחדש/שדרוג מרחוק. |
| `SHRIMPLY_BUILD_GIT_HASH` | לא | ללא | גיבוב commit SHA בן 40 תווים הנדרש לאימות תחזוקה מרחוק. |

### הפעלה מחדש ושדרוג מרחוק

במארח Linux המריץ Docker Compose, הריצו את מנהל התחזוקה לצד Compose:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

בצעו bind-mount ל-`./project-server-maintenance:/maintenance` אל תוך המכולה
(עגנו את התיקייה, לא את קובץ ה-socket עצמו), הגדירו
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` והעבירו
את `/shrimply.project.maintenance.v1.ProjectMaintenance/*` אם אתם משתמשים
בפרוקסי הפוך.

| אפשרות | ברירת מחדל | תיאור |
| --- | --- | --- |
| `--compose-file` | חובה | נתיב אל `compose.yaml`. |
| `--socket` | חובה | נתיב המארח עבור ה-Unix socket. |
| `--service` | `shrimply-project-server` | שם שירות Compose. |
| `--server-uid` | `10001` | מזהה UID במארח המורשה להתחבר ל-socket. |
| `--pull` | כבוי | בודק את הרישום כל 5 דקות לשדרוגים (אחרת בודק את התמונה המקומית כל 15 שניות להפעלה מחדש). |
