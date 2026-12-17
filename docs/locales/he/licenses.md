# רישיונות

Shrimply היא תוכנה חופשית תחת הרישיון הציבורי הכללי של גנו (GNU General Public License),
גרסה 3 ומעלה. [שרת החישוב](servers/compute-server.md) מורשה בנפרד תחת
הרישיון הציבורי הכללי של גנו אפרו (GNU Affero General Public License),
גרסה 3 ומעלה.

מנועי GPU אופציונליים, קודקים ומשקלי מודלים שמורדים נושאים תנאי רישיון משלהם,
החלים על רכיבי צד שלישי אלה ואינם מוחלפים על ידי רישיון ה-GPL או ה-AGPL של Shrimply.

## תנאי SDK וקודקים לא-חופשיים

| רכיב | תנאים |
| --- | --- |
| ממשקי GPU של NVIDIA | תכונות מואצות GPU משתמשות ב-[CUDA Toolkit ומנהל ההתקן של התצוגה](https://docs.nvidia.com/cuda/eula/), ב-[OptiX SDK](https://developer.nvidia.com/designworks/optix/download), ב-[Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) וב-[Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) של NVIDIA. עיינו בתנאים של NVIDIA לפני בנייה או שימוש בתכונות אלה. |
| RED R3D ו-Blackmagic RAW | רכיב עובד הקודק וחבילת ה-IPC מורשים תחת רישיון MIT. כל ערכת SDK של ספק וסביבת ריצה להפצה מחדש שומרות על תנאיהן: [הסכם הרישיון של RED R3D SDK](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) ו-[הסכם Blackmagic RAW SDK](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). ראו [מקודדים לא-חופשיים](editor/integrations/nonfree-codecs.md) להוראות הגדרה. |
| FDK AAC | גרסאות בנייה אופציונליות עם FDK AAC כפופות לדרישות נפרדות של הודעות זכויות, זמינות קוד מקור ופטנטים תחת [רישיון FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). ייצוא רגיל ב-Shrimply מקושר במקומו לספריית Shrimply AAC החופשית. |

## שרת החישוב ומשקלי מודלים

שרת החישוב עצמו מורשה תחת הרישיון הציבורי הכללי של גנו אפרו (GNU Affero General
Public License), גרסה 3 ומעלה
([compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)).
משקלי מודלים של צד שלישי שמורדים שומרים על הסכמי הרישיון שלהם:

<a id="minimax-h3-license"></a>

### MiniMax H3

משקלי יצירת הווידאו של MiniMax H3 כפופים ל-**MiniMax H3 Community
License Agreement**. השימוש מוגבל לטריטוריה המותרת (Applicable Territory,
המחריגה את האיחוד האירופי, הממלכה המאוחדת, קוריאה הדרומית וארצות הברית),
עם מגבלות נוספות על שימוש, הפצה ושימוש מסחרי.
קראו את [רישיון MiniMax H3 המקורי](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)
לפני הורדת המודל.

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 ו-2.5 כפופים ל-**bilibili Model Use License Agreement**.
קראו את ההסכם לפני הורדת המודלים:

- [רישיון IndexTTS המקורי](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [עותק מצורף ב-Shrimply](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

משקלי המודלים VGGT_SPARK ו-VGGT-1B מורשים תחת **Creative Commons
Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**.

### מודלים והודעות נוספים

משקלי מודלים ותלויות נוספות — כולל SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3) ו-Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) —
מפורטים בקובץ
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).

## גרפיקה וגופנים מצורפים ב-Ebi

Ebi כולל קטלוגי אייקונים וגופני מתמטיקה של צד שלישי תחת רישיונות קוד פתוח;
ראו [פיתוח Ebi](ebi/development.md#bundled-artwork-and-fonts) לקישורים אל הודעות
הזכויות של Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX
וגופני KaTeX, וראו את
[הרישיון הראשי](https://github.com/soirihiroka/shrimply/blob/main/LICENSE) ואת
[הודעות צד שלישי](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
במאגר לקבלת התנאים המלאים.
