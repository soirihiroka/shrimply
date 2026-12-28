# Zed

تتصل إضافة Zed (`editor/crates/ebi/editors/zed`) بـ `shrimply ebi lsp` عبر stdio.

## الإعداد

ابنِ الإضافة وثبّتها من جذر المستودع:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

ثبّت [Shrimply CLI](../../editor/cli.md) أو ضع الملف المستقل `ebi-lsp` ضمن `PATH`؛ راجع [خادم اللغة](language-server.md).

## التكوين

للإشارة إلى ملف تنفيذي مخصّص أو تثبيت سياق مشروع `.shrimplydb`، أضف ما يلي إلى ملف `settings.json` الخاص بـ Zed:

```json
{
  "languages": {
    "Ebi": {
      "language_servers": ["ebi-lsp"],
      "semantic_tokens": "full",
      "inlay_hints": { "enabled": true }
    }
  },
  "lsp": {
    "ebi-lsp": {
      "binary": {
        "path": "/absolute/path/to/shrimply",
        "arguments": ["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]
      }
    }
  }
}
```
