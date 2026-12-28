# Zed

התוסף של Zed (`editor/crates/ebi/editors/zed`) מתחבר אל `shrimply ebi lsp` דרך stdio.

## התקנה

בנו והתקינו את התוסף משורש המאגר:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

התקינו את [Shrimply CLI](../../editor/cli.md) או הציבו את `ebi-lsp` העצמאי ב-`PATH`; ראו [שרת שפה](language-server.md).

## תצורה

כדי להפנות לקובץ הרצה מותאם אישית או להצמיד הקשר של פרויקט `.shrimplydb`, הוסיפו ל-`settings.json` של Zed:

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
