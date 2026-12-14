# Zed

تتصل إضافة Zed (`editor/crates/ebi/editors/zed`) مباشرةً بـ
`shrimply ebi lsp` عبر stdio. للإشارة إلى ملف ثنائي أو مشروع مخصّص، أضف
ما يلي إلى ملف `settings.json` الخاص بـ Zed:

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
        "arguments": ["ebi", "lsp", "--project", "/path/to/project.shrimp"]
      }
    }
  }
}
```

ابنِ الإضافة وثبّتها محليًا من جذر المستودع:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
