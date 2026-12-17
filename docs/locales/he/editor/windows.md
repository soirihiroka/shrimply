# Windows

גרסאות בנייה ל-Windows נתמכות על ידי הקהילה.

## דרישות

- **מערכת הפעלה:** Windows 10 ומעלה (x86-64).
- **GPU:** כרטיס NVIDIA GPU (Turing עד Blackwell; ייתכן שגם GTX 900+ יעבוד) עם מנהלי התקן עדכניים של NVIDIA.
- **מנהל חבילות:** [WinGet](https://aka.ms/getwinget) (כלול ב-Windows App Installer).

## התקנה באמצעות WinGet

הריצו את סקריפט ההגדרה ב-PowerShell כדי לרשום את מקור ה-WinGet של Shrimply
ולהתקין את Shrimply Dev:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

אשרו את בקשת המנהל בהתקנה הראשונה עם אותו חשבון Windows, ולאחר מכן פתחו מסוף
חדש כדי להשתמש ב-`shrimply`.

לעדכון לגרסת הבנייה האחרונה:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
```

### ארכיון נייד

לחלופין, הורידו את ארכיון ה-`.zip` ל-Windows מתוך
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases), חלצו אותו
והריצו את `shrimply.exe`.
