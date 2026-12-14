# כיצד הוא עובד

שרת החישוב (`compute-server/src/main.py`) מריץ עומסי למידת מכונה וראייה ממוחשבת מחוץ לתהליך העורך מעל HTTP, באמצעות מטעני MessagePack ואירועים מוזרמים (`queued`, `progress`, `result`, `error`; פרוטוקול 4.1).

## נקודות קצה

| נקודת קצה | ייעוד | התקן |
| --- | --- | --- |
| `GET /` | מצב השרת, גרסת הפרוטוקול, יכולות, התקני Torch ועומס | — |
| `GET /tts/models`, `/pneuma/models`, `/video-generation/models` | קטלוגי המודלים הזמינים | — |
| `PUT /compute/device?device=<id>` | בחירת ההתקן הפעיל (`cpu`, `cuda:0`, …) | — |
| `PUT /compute/jobs/{job_id}/heartbeat`, `DELETE /compute/jobs/{job_id}` | שמירת משימה פעילה וביטול משימה (מזוהים לפי כותרת UUID‏ `Shrimply-Job-ID`) | — |
| `POST /transcriptions` | המרת דיבור לטקסט (Parakeet, Qwen3 ASR, Whisper, Distil-Whisper); אינדקסי מקטעים ב-16 kHz | CUDA או CPU |
| `POST /speech` | המרת טקסט לדיבור (Qwen3 TTS, IndexTTS 2 / 2.5); מחזיר WAV | CUDA או CPU |
| `POST /pneuma/conversions` | המרת קול (Pneuma, משקלים מקומיים בפורמט `.safetensors`/`.pth`); מחזיר WAV | CUDA או CPU |
| `POST /ocr` | זיהוי טקסט בתצוגה מקדימה (`PP-OCRv6-small`) מקובץ PNG אחד | CUDA או CPU |
| `POST /sam2/analyses` | סגמנטציית וידאו (SAM 2.1) מארכיון פריימים | CUDA או CPU |
| `POST /3dtracking/analyses` | מעקב מצלמה תלת-ממדי (COLMAP, VGGT-SLAM) מארכיון פריימים | COLMAP: CUDA/CPU; VGGT-SLAM: CUDA |
| `POST /video-generations` | יצירת וידאו (MiniMax H3, Wan 2.1 / 2.2) | CUDA בלבד |

## פורמטי מדיה ומגבלות

נקודות קצה של שמע מקבלות שמע מקודד (`{kind: "encoded", data: <bytes>}`, מפוענח באמצעות PyAV/FFmpeg) או PCM משולב (interleaved) מסוג float32 little-endian (`{kind: "pcm", data: <bytes>, sample_rate, channels}`). תמונות מעובדות באמצעות מפענחי רסטר של Pillow (עם התאמת כיוון EXIF והמרה ל-RGB; פורמטי EPS, PDF, PSD ו-WMF נדחים).

- **שמע:** מגבלת 512 MiB לאחר פענוח; מגבלת העלאה של 512 MiB לתמלול; מגבלת העלאה של 64 MiB ל-TTS (דגימת ייחוס עד 15 שניות) ולהמרת קול.
- **OCR:** קובץ PNG עד 64 MiB ועד 35,389,440 פיקסלים.
- **יצירת וידאו:** 256 MiB לכל פריט ייחוס, ו-512 MiB לכלל המדיה יחד.
- **ארכיוני פריימים:** מגבלת ארכיון של 8 GiB (עבור SAM 2: פריימים של 1024×1024, עד 16 MiB לפריים; עבור מעקב תלת-ממדי: עד 64 MiB לפריים JPEG).

ראו [רישיונות](licenses.md) לקבלת תנאי AGPL ותנאי משקלי המודלים.
