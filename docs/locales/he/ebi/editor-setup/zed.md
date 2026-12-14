# Zed

התוסף של Zed (`editor/crates/ebi/editors/zed`) מתחבר ישירות אל `shrimply ebi lsp` דרך stdio. כדי להפנות לקובץ בינארי או לפרויקט מותאם אישית, הוסיפו אל `settings.json` של Zed:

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

בנו והתקינו באופן מקומי משורש המאגר:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
