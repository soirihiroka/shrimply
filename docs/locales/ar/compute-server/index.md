# آلية العمل

يشغّل خادم الحوسبة (`compute-server/src/main.py`) أحمال عمل التعلم الآلي والرؤية الحاسوبية خارج عملية المحرر عبر HTTP باستخدام حمولات MessagePack والأحداث المتدفقة (`queued` و`progress` و`result` و`error`؛ البروتوكول 4.1).

## نقاط النهاية

| نقطة النهاية | الغرض | الجهاز |
| --- | --- | --- |
| `GET /` | حالة الخادم، وإصدار البروتوكول، والقدرات، وأجهزة Torch، والحمل | — |
| `GET /tts/models`, `/pneuma/models`, `/video-generation/models` | فهارس النماذج المتاحة | — |
| `PUT /compute/device?device=<id>` | تحديد الجهاز النشط (`cpu`، `cuda:0`، …) | — |
| `PUT /compute/jobs/{job_id}/heartbeat`, `DELETE /compute/jobs/{job_id}` | إبقاء المهمة نشطة وإلغاؤها (تُطابَق عبر ترويسة UUID باسم `Shrimply-Job-ID`) | — |
| `POST /transcriptions` | تحويل الكلام إلى نص (Parakeet، Qwen3 ASR، Whisper، Distil-Whisper)؛ فهارس مقاطع بتردد 16 kHz | CUDA أو CPU |
| `POST /speech` | تحويل النص إلى كلام (Qwen3 TTS، IndexTTS 2 / 2.5)؛ يُرجع ملف WAV | CUDA أو CPU |
| `POST /pneuma/conversions` | تحويل الصوت (Pneuma، أوزان `.safetensors`/`.pth` محلية)؛ يُرجع ملف WAV | CUDA أو CPU |
| `POST /ocr` | تعرّف نص المعاينة (`PP-OCRv6-small`) من صورة PNG واحدة | CUDA أو CPU |
| `POST /sam2/analyses` | تجزئة الفيديو (SAM 2.1) من أرشيف إطارات | CUDA أو CPU |
| `POST /3dtracking/analyses` | تتبّع الكاميرا ثلاثي الأبعاد (COLMAP، VGGT-SLAM) من أرشيف إطارات | COLMAP: CUDA/CPU؛ VGGT-SLAM: CUDA |
| `POST /video-generations` | توليد الفيديو (MiniMax H3، Wan 2.1 / 2.2) | CUDA فقط |

## تنسيقات الوسائط والحدود

تقبل نقاط نهاية الصوت الصوتَ المُرمَّز (`{kind: "encoded", data: <bytes>}`، يُفك ترميزه عبر PyAV/FFmpeg) أو صوت PCM المتشابك بترميز float32 ذي الترتيب الصغير (little-endian) (`{kind: "pcm", data: <bytes>, sample_rate, channels}`). تستخدم الصور مفكّكات الترميز النقطية في Pillow (تُدوَّر حسب بيانات EXIF إلى RGB؛ وتُرفَض ملفات EPS وPDF وPSD وWMF).

- **الصوت:** حد 512 MiB بعد فك الترميز؛ وحد 512 MiB للرفع في النسخ النصي؛ وحد 64 MiB للرفع في تحويل النص إلى كلام (بحد أقصى 15 ثانية للمرجع) وتحويل الصوت.
- **التعرّف الضوئي على الحروف (OCR):** صورة PNG بحجم يصل إلى 64 MiB و35,389,440 بكسل.
- **توليد الفيديو:** 256 MiB لكل عنصر مرجعي، و512 MiB لإجمالي الوسائط.
- **أرشيفات الإطارات:** الحد الأقصى للأرشيف 8 GiB (في SAM 2: إطارات بأبعاد 1024×1024، و16 MiB لكل إطار؛ وفي التتبّع ثلاثي الأبعاد: 64 MiB لكل إطار JPEG).

راجع [التراخيص](licenses.md) للاطلاع على شروط AGPL وشروط أوزان النماذج.
