# تثبيت خادم الحوسبة

شغّل أحمال عمل الاستدلال في Shrimply — الكلام، والتعرّف الضوئي على الحروف (OCR)، والتجزئة، والتتبّع ثلاثي الأبعاد، وتوليد الفيديو — على جهاز Linux محلي أو بعيد.

## التشغيل باستخدام Docker Compose

على نظام Linux بمعمارية x86-64، ثبّت Docker مع Compose. يتطلب الوصول إلى وحدة معالجة الرسوميات (GPU) أداة NVIDIA Container Toolkit و[Docker Compose 2.30.0 أو أحدث](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

احفظ [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml) في مجلد خاص به:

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

شغّل الخادم:

```console
$ docker compose up -d
```

تُنزَّل النماذج عند أول استخدام. يحتفظ Compose بذاكرة التخزين المؤقت لـ Hugging Face في `.docker/huggingface` بجانب `compose.yaml`. وتوضع نماذج تحويل الصوت المحلية (`.safetensors` أو `.pth`) في `.docker/pneuma/models`.

### وحدة معالجة الرسوميات (GPU) والمعالج (CPU)

يستخدم Compose صورة **CUDA 12.6** افتراضيًا. لاستخدام **CUDA 13.0** مع بطاقة NVIDIA GPU من معمارية Turing أو أحدث وبرنامج تشغيل متوافق:

```console
$ SHRIMPLY_SERVER_TAG=dev-cuda13 docker compose up -d
```

للاستخدام على المعالج (CPU) فقط، أزل `gpus: all` من `compose.yaml`. يتطلب توليد الفيديو وتتبع الكاميرا باستخدام VGGT-SLAM وجود CUDA؛ بينما يمكن تشغيل الكلام وOCR والتجزئة وتتبع COLMAP على CPU.

## ربط Shrimply

في **الإعدادات ← الخوادم ← خوادم الاستدلال**، أضف `http://127.0.0.1:8787` أو عنوان URL للمضيف البعيد، ثم اختر جهازًا ضمن **الحوسبة**.

يستخدم Compose شبكة المضيف (host networking). قيّد الوصول إلى العملاء الموثوقين لأن واجهة برمجة تطبيقات الحوسبة لا تتضمن مصادقة مدمجة.

راجع [آلية العمل](index.md) للاطلاع على دورة حياة الطلب والقدرات والحدود، و[التراخيص](licenses.md) للاطلاع على شروط AGPL وشروط أوزان النماذج.
