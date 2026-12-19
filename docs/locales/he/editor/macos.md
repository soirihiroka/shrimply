# macOS

## דרישות

- **מערכת הפעלה:** macOS 15 ומעלה.
- **חומרה:** Mac עם מעבד Apple Silicon או Intel.

## התקנה ב-Mac עם מעבד Intel

הורידו את `macos-x86_64.zip` מדף [הגרסאות](https://github.com/soirihiroka/shrimply/releases), חלצו את הקובץ והעבירו את היישום לתיקיית היישומים.

## התקנה באמצעות Homebrew (Apple Silicon)

התקינו את חבילת ה-cask של Shrimply:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

לעדכון לגרסת הבנייה האחרונה:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## הערות פלטפורמה

- חבילת ה-cask מסירה אוטומטית את מאפייני ההסגר (quarantine) של macOS בהתקנה
  ובשדרוג (Shrimply חתום בחתימה אד-הוק).
- Shrimply משתמש כברירת מחדל בסגנון החלון Liquid Glass ב-macOS; שנו סגנונות
  ב-**הגדרות ← מראה**.
