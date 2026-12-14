# VS Code

توفّر إضافة VS Code (`editor/crates/ebi/editors/vscode`) تمييزًا نحويًا بتنسيق TextMate
لملفات `.ebi` وتتصل بـ `shrimply ebi lsp`.

* انقر نقرًا مزدوجًا على تلميح النوع المستنتج المضمّن لإدراج تعليقه التوضيحي الصريح
  `: Type`.
* اضبط `ebi.server.path` لتجاوز مسار الملف التنفيذي، أو
  `ebi.server.arguments` (مثل
  `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`) لتثبيت
  سياق مشروع معيّن. أعد تحميل نافذة VS Code بعد تغيير إعدادات الخادم.
* تُعطّل الإضافة في مساحات العمل غير الموثوق بها.

لبناء حزمة VSIX وتثبيتها محليًا:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
