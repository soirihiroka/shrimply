# Linux

## المتطلبات

- **نظام التشغيل:** نظام Linux بمعمارية x86-64 (Fedora 44 أو ما يعادله).
- **وحدة معالجة الرسوميات:** برنامج تشغيل Vulkan 1.3، باستخدام NVDEC/NVENC على NVIDIA أو VA-API على AMD (Mesa RADV/RadeonSI) وIntel.
- **الصوت:** PipeWire أو PulseAudio (نظام ALSA وحده غير مدعوم).
- **مدير الحزم:** [Flatpak](https://flatpak.org).

## التثبيت باستخدام Flatpak

ثبّت Shrimply Tumbleweed (الإصدارات المتجددة من `main`) لحساب المستخدم الخاص بك:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

لتثبيت Shrimply Dev (إصدارات التطوير النشط من `dev`) إلى جانب Tumbleweed:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

للتحديث إلى أحدث الإصدارات:

```console
$ flatpak update dev.shrimply.Shrimply dev.shrimply.Shrimply.Dev
```

### الحزمة اليدوية

تتوفر أيضاً حزم مستقلة `shrimply-x86_64.flatpak` (Tumbleweed) و`shrimply-dev-x86_64.flatpak` (Dev) على [إصدارات GitHub](https://github.com/soirihiroka/shrimply/releases).

## تحديد وحدة معالجة الرسوميات

يحاول Shrimply تلقائيًا استخدام NVDEC، ثم VA-API، ثم فك تشفير الفيديو البرمجي. لاختيار محوّل Vulkan محدد، غيّر **الإعدادات ← الأداء ← جهاز التسريع** ثم أعد التشغيل، أو اضبط `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. واضبط `SHRIMPLY_GPU=nvdec` أو `SHRIMPLY_GPU=vaapi` لإلزام استخدام فك التشفير العتادي.

لتقليل الضوضاء في تتبع الأشعة ثلاثي الأبعاد على معالجات Intel Xe والوحدات الأحدث، ثبّت برنامج تشغيل Level Zero GPU من Intel لأداة Open Image Denoise.
