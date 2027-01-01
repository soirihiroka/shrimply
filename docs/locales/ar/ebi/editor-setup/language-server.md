# خادم اللغة

تتحقق تكاملات VS Code وZed وNeovim من وجود
[Shrimply CLI](../../editor/cli.md) في `PATH` و`~/.local/bin/shrimply`
ومواقع تطبيقات macOS القياسية قبل اللجوء إلى الأداة المستقلة `ebi-lsp` في
`PATH`.

## قيم المشروع الحيّة عند التمرير

عند استخدام `shrimply ebi lsp`، يؤدي تمرير المؤشر فوق مُدخل `reflect(...)` في ملف
`.ebi` محفوظ إلى إظهار القيمة المحلّلة لكل مقطع مطابق في جلسات
مشروع Shrimply النشطة. تُكتشف المشاريع في المجلدات الأعلى
تلقائيًا، أو يمكنك تمرير `--project /path/to/project.shrimplydb` صراحةً.
احفظ المخزن المؤقت (buffer) لرؤية القيم الحيّة.

## محررات LSP الأخرى

يمكن لأي محرر مزوّد بعميل LSP قياسي عبر stdio تشغيل `shrimply ebi lsp` (أو
أداة `ebi-lsp` مستقلة مبنية بالأمر `make -C editor/crates/ebi lsp-build`).
