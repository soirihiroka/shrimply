# רישיונות

Shrimply היא תוכנה חופשית תחת הרישיון הציבורי הכללי של גנו (GNU General Public License),
גרסה 3 ומעלה. שרת החישוב מורשה בנפרד תחת הרישיון הציבורי הכללי של גנו אפרו (GNU
Affero General Public License), גרסה 3 ומעלה.

חלק מהתכונות האופציונליות וממנועי ה-GPU תלויים בערכות SDK של ספקים, בסביבות ריצה או
במשקלי מודלים בעלי תנאי רישיון נפרדים. תנאים אלה חלים על רכיבי צד שלישי
ואינם מוחלפים על ידי רישיון ה-GPL או ה-AGPL של Shrimply.

## תנאי SDK וקודקים לא-חופשיים

| רכיב | תנאים |
| --- | --- |
| ממשקי GPU של NVIDIA | תכונות מואצות GPU משתמשות ב-[CUDA Toolkit ומנהל ההתקן של התצוגה](https://docs.nvidia.com/cuda/eula/), ב-[OptiX SDK](https://developer.nvidia.com/designworks/optix/download), ב-[Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) וב-[Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) של NVIDIA. עיינו בתנאים של NVIDIA לפני בנייה או שימוש בתכונות אלה. |
| RED R3D ו-Blackmagic RAW | רכיב עובד הקודק וחבילת ה-IPC מורשים תחת רישיון MIT. כל ערכת SDK של ספק וסביבת ריצה להפצה מחדש שומרות על תנאיהן: [הסכם הרישיון של RED R3D SDK](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) ו-[הסכם Blackmagic RAW SDK](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). ראו [קודקים לא-חופשיים](editor/integrations/nonfree-codecs.md) להוראות הגדרה. |
| FDK AAC | גרסאות בנייה אופציונליות עם FDK AAC כפופות לדרישות נפרדות של הודעות זכויות, זמינות קוד מקור ופטנטים תחת [רישיון FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). ייצוא רגיל ב-Shrimply מקושר במקומו לספריית Shrimply AAC החופשית. |

## רישיונות של רכיבים אחרים

- **שרת החישוב:** [רישיונות שרת החישוב](compute-server/licenses.md)
  מכסה את AGPLv3, MiniMax H3, IndexTTS, VGGT-1B ומשקלי מודלים נוספים
  שמורדים על פי דרישה.
- **Ebi:** [גרפיקה וגופנים מצורפים](ebi/development.md#bundled-artwork-and-fonts)
  מכסה את Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX
  וגופני המתמטיקה של KaTeX.

ראו את
[הרישיון הראשי](https://github.com/soirihiroka/shrimply/blob/main/LICENSE),
[רישיון שרת החישוב](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)
ו[הודעות צד שלישי](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
במאגר לקבלת התנאים המלאים.
