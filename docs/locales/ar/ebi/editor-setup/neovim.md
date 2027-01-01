# Neovim

يدعم تكامل Neovim ملفات `.ebi` وملفات `.sanim` القديمة. ويستخدم
Neovim 0.11 أو أحدث وعميل LSP المدمج فيه.

## الإعداد

استنسخ مستودع Shrimply وأضف ما يلي إلى `init.lua`، باستخدام المسار المطلق
لنسختك المستنسخة.

```lua
vim.opt.runtimepath:prepend('/path/to/shrimply/editor/crates/ebi/editors/neovim')
vim.lsp.enable('ebi')
```

ضع هذه الأسطر قبل أي أمر صريح لـ `filetype on` أو
`filetype plugin indent on` في `init.lua`.

ثبّت [Shrimply CLI](../../editor/cli.md) أو ضع الأداة المستقلة `ebi-lsp`
في `PATH`. راجع [إعداد خادم اللغة](language-server.md) لمعرفة أمر البناء المستقل
وقيم المشروع الحيّة. افتح ملف Ebi وشغّل
`:checkhealth vim.lsp` للتحقق مما إذا كان الخادم قد اتصل.

لتجاوز الأمر، أضف ما يلي قبل `vim.lsp.enable('ebi')`.
احذف `--project` ومساره للسماح لـ Shrimply باكتشاف المشروع من كل
ملف محفوظ.

```lua
vim.lsp.config('ebi', {
  cmd = { '/path/to/shrimply', 'ebi', 'lsp', '--project', '/path/to/project.shrimplydb' },
})
```

لاستخدام ملف تنفيذي مستقل في موقع مخصّص، استخدم
`cmd = { '/path/to/ebi-lsp' }`.

## التحرير

تستخدم مخازن Ebi المؤقتة تعليقات `#` وإزاحةً بمقدار أربع مسافات. يوفّر خادم اللغة
تمييزًا دلاليًا وتشخيصات. اضغط `K` لعرض التلميح عند التمرير، أو
`Ctrl-X Ctrl-O` في وضع الإدراج (Insert) للإكمال التلقائي. استخدم `:lua vim.lsp.buf.definition()`
للانتقال إلى التعريف و`:lua vim.lsp.buf.format()` لتنسيق المخزن المؤقت.
ولإظهار تلميحات الأنواع المستنتجة للمخزن المؤقت الحالي، شغّل
`:lua vim.lsp.inlay_hint.enable(true, { bufnr = 0 })`.
