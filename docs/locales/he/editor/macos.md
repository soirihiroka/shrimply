# macOS

## דרישות

- **מערכת הפעלה:** macOS 15 ומעלה.
- **חומרה:** Apple Silicon או Intel Mac עם Metal ו-VideoToolbox.

## התקנה ב-Mac עם מעבד Intel

הורידו את הארכיון `macos-x86_64.zip` עבור הערוץ שלכם מתוך [Releases](https://github.com/soirihiroka/shrimply/releases), חלצו אותו והעבירו את היישום לתיקיית Applications. גרסאות אלו משתמשות בחתימת ad-hoc. ההורדות האופציונליות עבור RED ו-Blackmagic RAW זמינות רק עבור Apple Silicon ב-macOS.

## התקנה באמצעות Homebrew (Apple Silicon)

התקינו את Shrimply Tumbleweed (גרסאות מתגלגלות מתוך `main`):

```console
$ brew install --cask soirihiroka/tap/shrimply
```

כדי להתקין את Shrimply Dev (גרסאות פיתוח פעילות מתוך `dev`) לצד Tumbleweed בתור `Shrimply Dev.app`:

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

כדי לעדכן לגרסאות העדכניות ביותר:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## הערות פלטפורמה

- שני ה-casks מסירים אוטומטית את מאפייני ההסגר (quarantine) של macOS בעת התקנה ושדרוג (Shrimply חתום ב-ad-hoc).
- Shrimply משתמש כברירת מחדל בסגנון החלון Liquid Glass ב-macOS; תוכלו לשנות סגנונות ב-**הגדרות ← מראה**.
