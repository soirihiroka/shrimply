# Zed

Die Zed-Erweiterung (`editor/crates/ebi/editors/zed`) verbindet sich über stdio mit `shrimply ebi lsp`.

## Einrichtung

Baue und installiere die Erweiterung aus dem Stammverzeichnis des Repositories:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

Installiere die [Shrimply CLI](../../editor/cli.md) oder lege die eigenständige Datei `ebi-lsp` in `PATH` ab; siehe [Language Server](language-server.md).

## Konfiguration

Um auf eine benutzerdefinierte ausführbare Datei zu verweisen oder einen `.shrimplydb`-Projektkontext festzulegen, füge Folgendes zur `settings.json` von Zed hinzu:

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
