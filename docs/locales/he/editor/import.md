# ייבוא

במחשב שולחני, בחרו **פתח פרויקט**, בחרו קובץ פרויקט או ציר זמן מעורך וידאו אחר, ובחרו היכן לשמור את פרויקט ה-`.shrimp` שהומר. בדקו את אזהרות ההמרה והשוו את ציר הזמן לעריכה המקורית לפני שתמשיכו.

## פורמטים נתמכים של פרויקטים וצירי זמן

| עורך או פורמט | קבצים נתמכים |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

אם בוחר הקבצים שלכם פותח חבילת `.fcpxmld` כתיקייה, בחרו את `Info.fcpxml` שבתוכה.

## טיפול במדיה בעת הייבוא

שמרו על קבצי המדיה המקושרים בנתיבים המתועדים בציר הזמן המקורי (או באותן תיקיות יחסיות בעת העברת פרויקט בין מחשבים). שמירת הפרויקט שהומר מבצעת רימקס (remux) ללא אובדן איכות של מקורות MKV ו-WebM מקושרים ל-MP4 לצד קובץ ה-`.shrimp` החדש, תוך שיתוף קובץ MP4 אחד בין קליפים המפנים לאותו מקור. קשרו מחדש קבצי MKV או WebM חסרים בעורך המקורי לפני ההמרה; קבצים לא מקוונים אחרים שומרים על הנתיבים השמורים שלהם כדי שתוכלו לקשר אותם מחדש ב-Shrimply.

כדי לרנדר ציר זמן מיובא מהמסוף, פתחו אותו ושמרו אותו תחילה כ-`.shrimp` בעורך; ראו [CLI](cli.md#render-a-project).
