# macOS

## דרישות

- **מערכת הפעלה:** macOS 15 ומעלה.
- **חומרה:** Mac עם מעבד Apple Silicon.
- **מנהל חבילות:** [Homebrew](https://brew.sh).

## התקנה באמצעות Homebrew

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
