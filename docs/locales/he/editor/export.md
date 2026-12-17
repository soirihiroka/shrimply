# ייצוא

לחצו על **ייצוא** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) בסרגל הכותרת כדי לרנדר את
ציר הזמן לקובצי וידאו, אנימציה, שמע או כתוביות.

## צירי זמן הניתנים לעריכה

במחשב, בחרו תבנית לציר הזמן תחת **ייצוא ← סוג קובץ**. שמרו את קובצי המקור עם ציר הזמן וקשרו אותם מחדש אם העברתם אותם.

הייצוא כולל חיתוכים וקישורים למדיה מקומית. אפקטים, כותרות, כתוביות ורצפים מקוננים יושמטו.

- **Final Cut Pro 7 XML** (`.xml`) — Adobe Premiere Pro, DaVinci Resolve
- **Final Cut Pro XML** (`.fcpxml`) — Final Cut Pro
- **OpenTimelineIO** (`.otio`) — DaVinci Resolve, Kdenlive
- **CMX 3600 EDL** (`.edl`) — חיתוכי וידאו בלבד. יש להפעיל ערוץ וידאו אחד בלבד. השמע והאפקטים יושמטו.

<span id="export-types"></span>

## וידאו ואנימציה

כל קודקי הווידאו מלבד GIF, Animated PNG, PNG, QuickTime Animation ו-FFV1
דורשים רוחב וגובה זוגיים לקנבס (מתחלקים ב-2).

| קודק וידאו | מכלים | מקודדי חומרה | שקיפות |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux ו-Windows), VA-API (AMD ו-Intel ב-Linux), VideoToolbox (macOS), MediaCodec (Android), WebCodecs (דפדפן) | לא |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux ו-Windows), WebCodecs (דפדפן) | לא |
| VP8 | MKV, WebM, AVI | CPU (ועוד WebCodecs היכן שנתמך) | MKV ו-WebM (שולחן עבודה) |
| VP9 | MP4, MKV, WebM, AVI | CPU (ועוד WebCodecs היכן שנתמך) | MKV ו-WebM (שולחן עבודה) |
| ProRes | MOV, MKV, AVI | CPU בלבד | פרופילים 4444 ו-4444 XQ |
| PNG | MOV, MKV, AVI | CPU בלבד | כן |
| QuickTime Animation | MOV | CPU בלבד | כן |
| FFV1 | MP4, MOV, MKV, AVI | CPU בלבד | כן |
| Animated PNG | APNG | CPU בלבד | כן |
| GIF | GIF | CPU בלבד | אלפא רקע מתחת ל-`128` |

H.264, H.265 ו-AV1 כוללים גם מקודדי גיבוי ב-CPU בשולחן העבודה, ו-Android יכול
לסגת למקודדי תוכנה של MediaCodec כאשר המכשיר מספק אותם. ב-[עורך הדפדפן](web.md),
חלונית הייצוא מאמתת את הרזולוציה וקצב הפריימים מול יכולות ה-WebCodecs של
הדפדפן לפני הקידוד.

### ייצוא פריים בודד

כדי ללכוד תמונת PNG סטטית בראש הניגון הנוכחי מבלי לפתוח את חלונית הייצוא, לחצו
לחיצה ימנית על קליפ וידאו או ערוץ וידאו בציר הזמן ובחרו **העתק פריים** או
**שמור פריים…**.

## שמע

כדי לייצא קליפים נבחרים של שמע ישירות, לחצו עליהם לחיצה ימנית בציר הזמן ובחרו
**ייצוא שמע…**, או בחרו פורמט שמע בלבד בחלונית ה-**ייצוא** הראשית:

| קודק שמע | קובצי שמע עצמאיים | מכלי וידאו |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | אין | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | אין | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

## כתוביות וטקסט פשוט

מכלי וידאו יכולים להטמיע זרמי כתוביות ישירות (`MOV_TEXT` ב-MP4/MOV, `WebVTT`
ב-WebM, `SubRip` ב-MKV), או שניתן לייצא קובצי כתוביות עצמאיים:

| פורמט או אפשרות | פלט |
| --- | --- |
| YTT | עיצוב YouTube, מיקום, הערות רובי ומקטעים מתוזמנים. |
| ASS | עיצוב, מיקום, סיבוב וחשיפות מתוזמנות (טקסט אנכי הופך לאופקי). |
| WebVTT | הדגשה, רובי, תזמון בתוך הכתובית, CSS נתמך ומיקום (טקסט מסובב הופך לאופקי). |
| SRT | טקסט והדגשה (רובי הופך ל-`base (annotation)`). |
| TXT | טקסט פשוט עם מעברי שורה ושורות ריקות בין הכתוביות. |
| ערוצים | מיזוג ערוצים פעילים לקובץ אחד או ייצוא `name-track-N.ext` לכל ערוץ (כתוביות ריקות מדולגות). |

<span id="command-line-rendering"></span>
לרינדור ללא ממשק גרפי מהמסוף, ראו [CLI](cli.md#render-a-project).
