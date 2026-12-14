# Windows

Windows נתמכת כרגע על ידי הקהילה.

## דרישות

* **מערכת הפעלה**: Windows 10 ומעלה (x86_64).
* **GPU**: כרטיס NVIDIA GPU תואם (Turing עד Blackwell; ייתכן שגם GTX 900+
  יעבוד) עם מנהלי התקן עדכניים של NVIDIA.

## התקנה

### WinGet

הריצו זאת ב-PowerShell כאשר [WinGet](https://aka.ms/getwinget) מותקן.

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

בשימוש הראשון, אשרו את בקשת המנהל עם אותו חשבון Windows.
[סקריפט ההתקנה](https://shrimply.pages.dev/install.ps1)
בודק את ערך ה-SHA-256 של אישור הקטלוג לפני שהוא נותן בו אמון במחשב זה
ורושם את המקור של Shrimply. לאחר מכן WinGet מתקין את Shrimply Dev עבור
החשבון שלכם. פתחו מסוף חדש כדי להריץ את `shrimply`.

כדי לעדכן את Shrimply Dev, הריצו

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### ארכיון ZIP נייד

הורידו את קובץ ה-ZIP ל-Windows מתוך [GitHub Releases](https://github.com/soirihiroka/shrimply/releases),
חלצו אותו והריצו את `shrimply.exe`.
