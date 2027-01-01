# Windows

גרסאות בנייה ל-Windows נתמכות על ידי הקהילה.

## דרישות

- **מערכת הפעלה:** Windows 10 ומעלה (x86-64).
- **GPU:** כרטיס NVIDIA GPU (Turing עד Blackwell; ייתכן שגם GTX 900+ יעבוד) עם מנהלי התקן עדכניים של NVIDIA.
- **מנהל חבילות:** [WinGet](https://aka.ms/getwinget) (כלול ב-Windows App Installer).

## התקנה באמצעות WinGet

הריצו את סקריפט ההתקנה ב-PowerShell כדי לרשום את מקור ה-WinGet של Shrimply ולהתקין את Shrimply Tumbleweed (גרסאות מתגלגלות מתוך `main`):

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

כדי להתקין את Shrimply Dev (גרסאות פיתוח פעילות מתוך `dev`) לצד Tumbleweed (חושף את `shrimply-dev`):

```powershell
irm https://shrimply.pages.dev/install-dev.ps1 | iex
```

אשרו את בקשת מנהל המערכת בהתקנה הראשונה עם אותו חשבון Windows, ולאחר מכן פתחו מסוף חדש כדי להשתמש ב-`shrimply` (או `shrimply-dev`).

כדי לעדכן לגרסאות העדכניות ביותר:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### ארכיון נייד

לחלופין, הורידו את ארכיון ה-`.zip` ל-Windows (`shrimply-windows-x86_64.zip` עבור Tumbleweed או `shrimply-dev-windows-x86_64.zip` עבור Dev) מתוך [GitHub Releases](https://github.com/soirihiroka/shrimply/releases), חלצו אותו והריצו את `shrimply.exe` עבור Tumbleweed או את `shrimply-dev.exe` עבור Dev.
