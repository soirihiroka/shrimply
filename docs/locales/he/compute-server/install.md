# התקנת שרת החישוב

הריצו את עומסי ההסקה של Shrimply — דיבור, OCR, סגמנטציה, מעקב תלת-ממדי
ויצירת וידאו — על מכונת Linux מקומית או מרוחקת.

## הרצה עם Docker Compose

ב-Linux ארכיטקטורת x86-64, התקינו Docker עם Compose. גישה ל-GPU דורשת את NVIDIA
Container Toolkit ואת [Docker Compose 2.30.0 ומעלה](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

שמרו את [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
בתיקייה משלו:

```docker-compose
name: server

services:
  server:
    image: ghcr.io/soirihiroka/shrimply-compute:${SHRIMPLY_SERVER_TAG:-dev}
    gpus: all
    network_mode: host
    volumes:
      - ./.docker/huggingface:/root/.cache/huggingface
      - ./.docker/pneuma/models:/app/models
    healthcheck:
      test: curl -fso /dev/null http://localhost:8787/
      interval: 10s
      timeout: 3s
      retries: 3
      start_period: 5m
```

הפעילו את השרת:

```console
$ docker compose up -d
```

מודלים יורדים בשימוש הראשון. Compose שומר את מטמון Hugging Face בתיקייה
`.docker/huggingface` לצד `compose.yaml`. מודלים מקומיים להמרת קול
(`.safetensors` או `.pth`) נמצאים ב-`.docker/pneuma/models`.

### GPU ו-CPU

כברירת מחדל Compose משתמש בתמונת **CUDA 12.6**. עבור **CUDA 13.0** עם
כרטיס NVIDIA GPU מארכיטקטורת Turing ומעלה ומנהל התקן תואם:

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

לשימוש ב-CPU בלבד, הסירו את `gpus: all` מ-`compose.yaml`. יצירת וידאו
ומעקב מצלמה ב-VGGT-SLAM דורשים CUDA; דיבור, OCR, סגמנטציה ומעקב
COLMAP יכולים לרוץ על CPU.

## חיבור Shrimply

ב-**הגדרות ← שרתים ← שרתי הסקה**, הוסיפו את `http://127.0.0.1:8787`
או את כתובת ה-URL של השרת המרוחק, ולאחר מכן בחרו התקן תחת **חישוב**.

Compose משתמש ברשת המארח (host networking). הגבילו את הגישה ללקוחות מהימנים בלבד,
משום שלממשק ה-API של החישוב אין אימות מובנה.

ראו [כיצד הוא עובד](index.md) עבור מחזור חיי הבקשה, היכולות והמגבלות,
ואת [רישיונות](licenses.md) עבור תנאי AGPL ומשקלי המודלים.
