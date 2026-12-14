# ייבוא

במחשב שולחני, בחרו **פתח פרויקט** ובחרו קובץ פרויקט או ציר זמן, ולאחר מכן בחרו היכן לשמור את פרויקט ה-`.shrimp` שהומר. בדקו את אזהרות הייבוא והשוו את העריכה שהומרה למקור לפני שתמשיכו.

## פורמטי פרויקטים נתמכים

| עורך או פורמט | קבצים |
| --- | --- |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |

אם בוחר הקבצים מציג חבילת `.fcpxmld` כתיקייה, פתחו את הקובץ `Info.fcpxml` שבתוכה.

## טיפול במדיה בעת הייבוא

שמרו על קבצי המדיה המקושרים זמינים בנתיבים שמופיעים בציר הזמן המקורי. שמירת הפרויקט המיובא כותבת קבצי מדיה מסוג MKV ו-WebM שעברו רימקס (remux) לקבצי MP4 לצד קובץ ה-`.shrimp` החדש. קליפים החולקים את אותו מקור חולקים קובץ MP4 אחד. קשרו מחדש קבצי MKV או WebM חסרים לפני הייבוא. קבצים חסרים אחרים נשארים מקושרים כדי שתוכלו לקשר אותם מחדש בתוך Shrimply.

כדי לרנדר ציר זמן מיובא מהמסוף, פתחו אותו ושמרו אותו תחילה כ-`.shrimp` בעורך. ראו [CLI](cli.md#render-a-project).
