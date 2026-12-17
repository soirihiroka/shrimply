# מקודדים לא-חופשיים

גרסאות שולחן העבודה ב-Linux, macOS ו-Windows יכולות לפענח חומרי גלם מקומיים של RED R3D (`.r3d`) ו-Blackmagic RAW (`.braw`) דרך תהליך עבודה (worker) מבודד מבלי לשלב ערכות SDK קנייניות של יצרנים בתוך קובץ ההרצה הראשי של העורך.

## הגדרה לפי פורמט

| פורמט | זמינות | הגדרה |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak, אפליקציית macOS ל-Apple Silicon, גרסת Windows x86-64 | פתחו את **הגדרות ← אינטגרציות ← מקודדים לא-חופשיים**, עיינו בהסכם הרישיון של היצרן, הורידו את המתאם וספריות הריצה, והפעילו את הפענוח עבור קליפים חדשים. |
| Blackmagic RAW (`.braw`) ובניות מותאמות אישית | בנייה מקוד מקור | בנו את תהליך העבודה ומתאמי היצרנים מול ערכות ה-SDK של היצרנים, ולאחר מכן הפנו את `SHRIMPLY_BRAW_WORKER` או `SHRIMPLY_RED_WORKER` אל קובץ ההרצה של תהליך העבודה. ראו [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) לגרסאות SDK ודגלי בנייה. |

לתנאי הרישוי של ערכות ה-SDK וספריות הריצה של היצרנים, ראו [רישיונות](../../licenses.md#nonfree-sdk-and-codec-terms).
