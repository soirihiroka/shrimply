# Android

## דרישות

- **מערכת הפעלה:** Android 13 ומעלה.
- **חומרה:** מכשיר ARM 64-bit (`arm64-v8a`) עם Vulkan 1.1 ורמת תכונות חומרה Android Vulkan hardware feature level 1.
- **מנהל חבילות:** [Obtainium](https://obtainium.imranr.dev) (עוקב אחר GitHub Releases לעדכונים אוטומטיים).

## התקנה באמצעות Obtainium

1. התקינו את [Obtainium](https://obtainium.imranr.dev) במכשיר שלכם.
2. פתחו את [הוספת Shrimply Tumbleweed ל-Obtainium](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Afalse%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D) והקישו על **הוסף** כדי להתקין גרסאות מתגלגלות מתוך `main`.
3. באופן אופציונלי, פתחו את [הוספת Shrimply Dev ל-Obtainium](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app.dev%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%20Dev%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Atrue%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-dev-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D) כדי להתקין גרסאות פיתוח פעילות מתוך `dev` זו לצד זו (`dev.shrimply.app.dev`).

### APK ידני

לחלופין, הורידו את `shrimply-android-arm64.zip` (Tumbleweed) או `shrimply-dev-android-arm64.zip` (Dev) מתוך [GitHub Releases](https://github.com/soirihiroka/shrimply/releases), חלצו את קובץ ה-`.apk` המצורף והתקינו אותו ישירות.

## קבצים ואחסון

פתחו מדיה דרך בורר המסמכים של המערכת כדי לייבא עותק. פרויקטים שמורים ורינדורים
מיוצאים מופיעים באפליקציית **קבצים (Files)** של Android.
