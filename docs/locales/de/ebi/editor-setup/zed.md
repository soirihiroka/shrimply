# Zed

Die Zed-Erweiterung (`editor/crates/ebi/editors/zed`) verbindet sich direkt über stdio mit
`shrimply ebi lsp`. Um auf eine benutzerdefinierte Binärdatei oder ein Projekt zu verweisen,
füge Folgendes zur `settings.json` von Zed hinzu:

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

Lokal aus dem Stammverzeichnis des Repositories bauen und installieren:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
