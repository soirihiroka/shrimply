# התקנת שרת הפרויקטים

## הרצה עם Docker

צרו קובץ `project-server.env` עם פרטי התחברות (לחשבון זה יש גישה לכל הפרויקטים בשרת):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

שמרו את `compose.yaml` לצד `project-server.env` והפעילו אותו באמצעות `docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:dev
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

הגדרה זו מאזינה בכתובת `127.0.0.1:27486` לשימוש מקומי או מאחורי פרוקסי הפוך. לגישה ישירה ברשת המקומית (LAN) עם גילוי DNS-SD, החליפו את `ports` ב-`network_mode: host` והגדירו את `SHRIMPLY_PROJECT_SERVER_NAME` כדי ש-Docker לא ידווח את מזהה הקונטיינר.

## אחסון

השרת שומר את `/data/projects.sqlite` (מטא-נתונים וטקסט מוטמע) לצד `/data/projects.sqlite.blobs/` (מדיה מבוססת-תוכן, שנגזרת מהוספת `.blobs` לנתיב מסד הנתונים).

כדי לחבר תיקיות מהמארח (bind-mount) במקום אמצעי אחסון בשם (named volume), ודאו שהן ניתנות לכתיבה על ידי מזהה המשתמש והקבוצה `10001` בקונטיינר (למשל `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) ועגנו ב-`/data` (ולחלופין דיסק שני ב-`/data/projects.sqlite.blobs`). עצרו את השרת לפני גיבוי או העברה של שני הנתיבים יחד.

## תצורה

### משתני סביבה

| משתנה | חובה | ברירת מחדל | תיאור |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | כן | — | שם משתמש להתחברות (לא ריק, ללא `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | כן | — | סיסמת התחברות (לא ריקה). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | לא | שם המארח | שם תצוגה עבור `GET /v1`, הקטלוג וגילוי LAN (עד 80 תווים). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | לא | פעיל (לא ב-loopback) | הגדירו ל-`0` כדי להשבית גילוי DNS-SD ברשת המקומית (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | לא | כבוי | נתיב שקע Unix מתוך `packaging/project-server-maintenance.py` להפעלה מחדש או שדרוג מרחוק. |
| `SHRIMPLY_BUILD_GIT_HASH` | לא | — | מזהה SHA של קומיט בן 40 תווים המדווח על ידי `GET /v1` ו-`--build-info` (נדרש לתחזוקה מרחוק). |

### ארגומנטים בשורת הפקודה

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- ברירת המחדל של `LISTEN_ADDRESS` היא `0.0.0.0:27486`.
- ברירת המחדל של `DATABASE_PATH` היא `/data/projects.sqlite` ב-Docker.
- `--version` ו-`--build-info` מדפיסים מטא-נתונים של גרסה ופרוטוקול ויוצאים.

## התחברות מתוך Shrimply

1. הוסיפו את כתובת ה-URL של השרת (למשל `http://127.0.0.1:27486`) ב-**הגדרות ← שרתים ← שרתי פרויקטים** והתחברו (או השתמשו ב-`shrimply project login`). שמות מארח ללא סכימה מנסים HTTPS תחילה, ולאחר מכן HTTP בפורט `27486`.
2. [צרו או פתחו פרויקט משותף](index.md#shared-projects) מתוך המשגר.

מאחורי פרוקסי הפוך, סיימו את ה-HTTPS בפרוקסי והעבירו את `GET /v1`, `/shrimply.project.v4.ProjectSignIn/*` ו-`/shrimply.project.v4.ProjectService/*` מעל HTTP/2 לא מוצפן (תוך הסרת כל תחילית נתיב ב-URL).

## הפעלה מחדש ושדרוג מרחוק

במארח Linux המריץ Docker Compose, הפעילו את מנהל התחזוקה:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

עגנו את `./project-server-maintenance:/maintenance` לתוך הקונטיינר (לא את קובץ השקע עצמו), הגדירו `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`, והעבירו את `/shrimply.project.maintenance.v1.ProjectMaintenance/*` אם אתם משתמשים בפרוקסי הפוך.

| אפשרות | ברירת מחדל | תיאור |
| --- | --- | --- |
| `--compose-file` | חובה | נתיב אל `compose.yaml`. |
| `--socket` | חובה | נתיב במארח עבור שקע ה-Unix. |
| `--service` | `shrimply-project-server` | שם השירות ב-Compose. |
| `--server-uid` | `10001` | מזהה המשתמש (UID) במארח המורשה להתחבר לשקע. |
| `--pull` | כבוי | בדיקת מאגר התמונות כל 5 דקות לשדרוגים (אחרת בודק את התמונה המקומית כל 15 שניות להפעלה מחדש). |
