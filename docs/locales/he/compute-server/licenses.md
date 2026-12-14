# רישיונות שרת החישוב

שרת החישוב עצמו מורשה תחת הרישיון הציבורי הכללי של גנו אפרו (GNU Affero General Public
License), גרסה 3 ומעלה. ראו
[compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE).

האצת GPU מסתמכת על
[CUDA Toolkit ומנהל ההתקן של התצוגה](https://docs.nvidia.com/cuda/eula/) של NVIDIA.
השרת גם מוריד משקלי מודלים של צד שלישי על פי דרישה. משקלים אלה שומרים על
תנאי הרישיון שלהם ואינם מכוסים תחת רישיון ה-AGPL של השרת.

## רישיונות מודלים מוגבלים

<a id="minimax-h3-license"></a>

### MiniMax H3

משקלי יצירת הווידאו של MiniMax H3 כפופים ל-**MiniMax H3 Community
License Agreement**. השימוש מוגבל לטריטוריה המותרת (Applicable Territory),
המחריגה את האיחוד האירופי, הממלכה המאוחדת, קוריאה הדרומית וארצות הברית,
וכוללת מגבלות נוספות על שימוש, הפצה ושימוש מסחרי.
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

## מודלים והודעות נוספים

משקלי מודלים ותלויות נוספות — כולל SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3) ו-Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) —
מתועדים בקובץ
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).
