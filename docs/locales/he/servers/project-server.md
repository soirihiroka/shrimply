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

שותפים לעריכה שומרים על סמני ניגון ובחירות עצמאיים. עריכות שאינן חופפות
ממוזגות אוטומטית על גבי המהדורה האחרונה; עריכה פעילה דורשת חיבור לשרת.

- השתמשו ב**שמירה בשם** כדי לייצא קובץ `.shrimp` עצמאי ואת תיקיית `.media`
  הסמוכה לו (העבירו את שניהם יחד).
- רנדרו סצנות של [Blender](../editor/integrations/blender.md) ו-
  [Manim](../editor/integrations/manim.md) לקובצי מדיה לפני הוספתן לפרויקט
  משותף.
- **הגדרות ← מטמון ← ניקוי** מסיר מדיה שהורדה מקומית ונכסי Ebi מרוחקים
  שקובעו, מבלי להשפיע על אחסון השרת.

### היסטוריית גרסאות ב-CLI

שדרגו את Shrimply ואת שרת הפרויקטים יחד. פנו לפרויקט משותף ב-CLI באמצעות
`SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

השמיטו את `--dry-run` כדי לפרסם את המהדורה ששוחזרה כראש חדש (`--expected-head`
מבטל את הפעולה אם נחתו בינתיים עריכות חדשות יותר).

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

המכולה מאחסנת את `/data/projects.sqlite` לצד `/data/projects.sqlite.blobs/`.
כדי לבצע bind-mount לתיקיות מארח במקום volume בעל שם, אפשרו כתיבה עבור
UID/GID `10001` (לדוגמה,
`sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) ועגנו אותן
ב-`/data`. עצרו את השרת לפני גיבוי או העברה של שני הנתיבים יחד.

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
