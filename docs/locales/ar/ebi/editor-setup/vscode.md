# VS Code

توفّر إضافة VS Code (`editor/crates/ebi/editors/vscode`) تمييزًا نحويًا لملفات `.ebi` وتتصل بـ `shrimply ebi lsp`. تُعطّل الإضافة في مساحات العمل غير الموثوق بها.

## الإعداد

ابنِ حزمة VSIX وثبّتها محليًا:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

ثبّت [Shrimply CLI](../../editor/cli.md) أو ضع الملف المستقل `ebi-lsp` ضمن `PATH`؛ راجع [خادم اللغة](language-server.md).

## التكوين والتحرير

- انقر نقرًا مزدوجًا على تلميح النوع المستنتج المضمّن لإدراج تعليقه التوضيحي الصريح `: Type`.
- اضبط `ebi.server.path` لتجاوز مسار الملف التنفيذي، أو `ebi.server.arguments` (مثل `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`) لتثبيت سياق مشروع معيّن، ثم أعد تحميل نافذة VS Code.
