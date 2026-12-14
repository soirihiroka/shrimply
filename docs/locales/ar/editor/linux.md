# Linux

## المتطلبات

* نظام Linux بمعمارية x86_64 (Fedora 44 أو ما يعادله).
* **وحدة معالجة الرسوميات**: برنامج تشغيل Vulkan 1.3. يستخدم فك/ترميز الفيديو العتادي تقنية NVDEC/NVENC على NVIDIA، وتقنية VA-API على AMD (Mesa RADV/RadeonSI) وIntel.
* **الصوت**: **PipeWire** أو **PulseAudio** (نظام ALSA وحده غير مدعوم).

## التثبيت

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

تتوفر أيضًا حزم Flatpak اليدوية (`shrimply-nori-x86_64.flatpak`) على [إصدارات GitHub](https://github.com/soirihiroka/shrimply/releases).

## تحديد وحدة معالجة الرسوميات

يحاول التحديد التلقائي استخدام NVDEC، ثم VA-API، ثم فك تشفير الفيديو البرمجي. لاختيار محوّل Vulkan محدد، اضبط **الإعدادات ← الأداء ← جهاز التسريع** ثم أعد التشغيل، أو اضبط `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. لإلزام استخدام واجهة فيديو عتادية خلفية، اضبط `SHRIMPLY_GPU=nvdec` أو `SHRIMPLY_GPU=vaapi`.

لتقليل الضوضاء في تتبع الأشعة ثلاثي الأبعاد على معالجات Intel Xe والوحدات الأحدث، ثبّت برنامج تشغيل Level Zero GPU من Intel لأداة Open Image Denoise.
