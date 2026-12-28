# خادم الحوسبة

شغّل نماذج Shrimply للكلام والتعرّف الضوئي على الحروف وتجزئة الفيديو وتتبّع
الكاميرا ثلاثي الأبعاد وتوليد الفيديو على جهاز Linux محلي أو بعيد بمعمارية
x86-64. تظهر خوادم الحوسبة في واجهة المحرر ضمن
**الإعدادات ← الخوادم ← خوادم الاستدلال**.

## التشغيل باستخدام Docker Compose

على نظام Linux بمعمارية x86-64، ثبّت Docker مع Compose. يتطلب التسريع عبر وحدة
معالجة الرسوميات تثبيت NVIDIA Container Toolkit و
[Docker Compose 2.30.0 أو أحدث](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

احفظ [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
في مجلد خاص به:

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

شغّل الحاوية:

```console
$ docker compose up -d
```

تُنزَّل النماذج عند أول استخدام داخل `.docker/huggingface` بجانب `compose.yaml`.
ضع أوزان تغيير الصوت المحلية لـ Pneuma (`.safetensors` أو `.pth`) داخل
`.docker/pneuma/models`.

### صور GPU و CPU

- - CUDA 12.6 هي الصورة الافتراضية (`tumbleweed`، أو `dev` لقناة Dev).
- CUDA 13.0 (لوحدات معالجة رسوميات NVIDIA من معمارية Turing أو أحدث مع برنامج
  تشغيل متوافق):

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- احذف `gpus: all` من `compose.yaml`. تعمل نماذج الكلام وOCR وتجزئة SAM 2
  وتتبّع الكاميرا COLMAP على المعالج (CPU)؛ بينما يتطلب توليد الفيديو وVGGT-SLAM
  دعم CUDA.

## ربط Shrimply

1. افتح **الإعدادات ← الخوادم ← خوادم الاستدلال** وأضف `http://127.0.0.1:27487`
   (أو عنوان URL للمضيف البعيد).
2. اختر الجهاز النشط (`cuda:0` أو `cpu` وهكذا) ضمن **الحوسبة**.

يستخدم Compose شبكة المضيف ولا يتضمن الخادم مصادقة مدمجة، لذا قيّد المنفذ
`27487` بالعملاء الموثوقين أو ضعه خلف وكيل مزوّد بالمصادقة.

## أعباء العمل المدعومة

راجع [الذكاء الاصطناعي المحلي](../editor/integrations/local-ai.md) لمعرفة كيفية استخدام كل
أداة في المحرر، و[التراخيص](../licenses.md#compute-server-and-model-weights)
لشروط رخصة AGPLv3 وأوزان النماذج.

| أداة المحرر | النماذج | الجهاز |
| --- | --- | --- |
| النسخ الصوتي (ترجمات تحويل الكلام إلى نص) | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA أو CPU |
| تحويل النص إلى كلام وتوليد الكلام | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA أو CPU |
| معدّل صوت تغيير الصوت | Pneuma (أوزان `.safetensors` / `.pth` محلية) | CUDA أو CPU |
| تحديد النص في المعاينة المتوقفة (OCR) | PP-OCRv6-small | CUDA أو CPU |
| معدّل الرسوم النقطية Segment Anything 2 | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA أو CPU |
| تتبّع الكاميرا ثلاثي الأبعاد على المقاطع ثلاثية الأبعاد | COLMAP (CUDA أو CPU)، وVGGT-SLAM (CUDA فقط) | CUDA أو CPU |
| مقاطع توليد الفيديو | MiniMax H3, Wan 2.1 / 2.2 | CUDA فقط |
