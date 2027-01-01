# שרת חישוב

הריצו את מודלי הדיבור, ה-OCR, סגמנטציית הווידאו, מעקב המצלמה התלת-ממדי
ויצירת הווידאו של Shrimply על מחשב Linux בארכיטקטורת x86-64 מקומי או מרוחק.
בממשק העורך, שרתי חישוב מופיעים תחת **הגדרות ← שרתים ← שרתי הסקה**.

## הרצה עם Docker Compose

ב-Linux בארכיטקטורת x86-64, התקינו Docker עם Compose. האצת GPU דורשת את
NVIDIA Container Toolkit ואת
[Docker Compose 2.30.0 ומעלה](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

שמרו את [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
בתיקייה משלו:

```docker-compose
name: server

services:
  server:
    image: ghcr.io/soirihiroka/shrimply-compute:${SHRIMPLY_SERVER_TAG:-tumbleweed}
    gpus: all
    network_mode: host
    environment:
      SHRIMPLY_SERVER_PORT: ${SHRIMPLY_SERVER_PORT:-27487}
    volumes:
      - ./.docker/huggingface:/root/.cache/huggingface
      - ./.docker/pneuma/models:/app/models
    healthcheck:
      test: curl -fso /dev/null http://localhost:$${SHRIMPLY_SERVER_PORT}/
      interval: 10s
      timeout: 3s
      retries: 3
      start_period: 5m
```

הפעילו את המכולה:

```console
$ docker compose up -d
```

מודלים יורדים בשימוש הראשון אל `.docker/huggingface` לצד `compose.yaml`.
מקמו משקלי המרת קול מקומיים של Pneuma (`.safetensors` או `.pth`) בתוך
`.docker/pneuma/models`.

### תמונות GPU ו-CPU

- - CUDA 12.6 היא תמונת ברירת המחדל (`tumbleweed`, או `dev` עבור ערוץ Dev).
- CUDA 13.0 (עבור כרטיסי NVIDIA GPU מדור Turing ומעלה עם מנהל התקן תואם):

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- הסירו את `gpus: all` מ-`compose.yaml`. דיבור, OCR, סגמנטציית SAM 2 ומעקב
  מצלמה COLMAP פועלים על CPU; יצירת וידאו ו-VGGT-SLAM דורשים CUDA.

## חיבור Shrimply

1. פתחו את **הגדרות ← שרתים ← שרתי הסקה** והוסיפו את `http://127.0.0.1:27487`
   (או את כתובת ה-URL של המארח המרוחק).
2. בחרו את ההתקן הפעיל (`cuda:0`, `cpu` וכן הלאה) תחת **חישוב**.

Compose משתמש ברשת המארח ולשרת אין אימות מובנה, לכן הגבילו את פורט `27487`
ללקוחות מהימנים או הציבו אותו מאחורי פרוקסי מאומת.

## עומסי עבודה נתמכים

ראו [בינה מלאכותית מקומית](../editor/integrations/local-ai.md) כדי ללמוד כיצד
להשתמש בכל כלי בעורך, ו[רישיונות](../licenses.md#compute-server-and-model-weights)
לתנאי AGPLv3 ומשקלי המודלים.

| כלי בעורך | מודלים | התקן |
| --- | --- | --- |
| תמלול (כתוביות דיבור לטקסט) | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA או CPU |
| טקסט לדיבור ויצירת דיבור | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA או CPU |
| משנה שמע שינוי קול | Pneuma (משקלים מקומיים `.safetensors` / `.pth`) | CUDA או CPU |
| בחירת טקסט בתצוגה מקדימה מושהית (OCR) | PP-OCRv6-small | CUDA או CPU |
| משנה רסטר Segment Anything 2 | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA או CPU |
| מעקב מצלמה תלת-ממדי על קטעי תלת-ממד | COLMAP (CUDA או CPU), VGGT-SLAM (CUDA בלבד) | CUDA או CPU |
| קטעי יצירת וידאו | MiniMax H3, Wan 2.1 / 2.2 | CUDA בלבד |
