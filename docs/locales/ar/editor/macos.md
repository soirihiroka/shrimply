# macOS

## المتطلبات

- **نظام التشغيل:** macOS 15 أو أحدث.
- **العتاد:** جهاز Mac بمعالج Apple Silicon أو Intel.

## التثبيت على أجهزة Mac بمعالج Intel

نزّل الملف `macos-x86_64.zip` من [الإصدارات](https://github.com/soirihiroka/shrimply/releases) وفك ضغطه وانقل التطبيق إلى مجلد التطبيقات.

## التثبيت باستخدام Homebrew (Apple Silicon)

ثبّت حزمة Shrimply cask:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

للتحديث إلى أحدث إصدار:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## ملاحظات المنصة

- تزيل حزمة cask سمات العزل (quarantine) في macOS تلقائيًا عند التثبيت والترقية (تطبيق Shrimply موقّع توقيعًا مخصصًا ad-hoc).
- يستخدم Shrimply نمط النوافذ Liquid Glass افتراضيًا على macOS؛ ويمكنك تغيير الأنماط في **الإعدادات ← المظهر**.
