# macOS

## المتطلبات

- **نظام التشغيل:** macOS 15 أو أحدث.
- **العتاد:** جهاز Mac بمعالج Apple Silicon أو Intel يدعم Metal وVideoToolbox.

## التثبيت على أجهزة Mac بمعالج Intel

نزّل أرشيف `macos-x86_64.zip` الخاص بقناتك من [الإصدارات](https://github.com/soirihiroka/shrimply/releases)، وفك ضغطه، ثم انقل التطبيق إلى مجلد Applications. تستخدم هذه الإصدارات توقيعاً مؤقتاً (ad-hoc). تتوفر تنزيلات RED وBlackmagic RAW الاختيارية لمعالجات Apple Silicon فقط على نظام macOS.

## التثبيت باستخدام Homebrew (Apple Silicon)

ثبّت Shrimply Tumbleweed (الإصدارات المتجددة من `main`):

```console
$ brew install --cask soirihiroka/tap/shrimply
```

لتثبيت Shrimply Dev (إصدارات التطوير النشط من `dev`) إلى جانب Tumbleweed باسم `Shrimply Dev.app`:

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

للتحديث إلى أحدث الإصدارات:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## ملاحظات المنصة

- تزيل كلتا الحزمتين سمات العزل في macOS تلقائياً عند التثبيت والترقية (تطبيق Shrimply موقّع بشكل مؤقت).
- يستخدم Shrimply نمط نوافذ Liquid Glass افتراضياً على macOS؛ يمكنك تغيير الأنماط من **الإعدادات ← المظهر**.
