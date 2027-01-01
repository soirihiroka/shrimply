# VS Code

Die VS Code-Erweiterung (`editor/crates/ebi/editors/vscode`) bietet Syntaxhervorhebung für `.ebi` und verbindet sich mit `shrimply ebi lsp`. Die Erweiterung ist in nicht vertrauenswürdigen Workspaces deaktiviert.

## Einrichtung

Baue und installiere die VSIX-Datei lokal:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

Installiere die [Shrimply CLI](../../editor/cli.md) oder lege die eigenständige Datei `ebi-lsp` in `PATH` ab; siehe [Language Server](language-server.md).

## Konfiguration und Bearbeitung

- Doppelklicke auf einen abgeleiteten Typ-Inlay-Hinweis, um dessen explizite `: Type`-Annotation einzufügen.
- Setze `ebi.server.path`, um den Pfad zur ausführbaren Datei zu überschreiben, oder `ebi.server.arguments` (wie `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`), um einen Projektkontext festzulegen, und lade dann das VS Code-Fenster neu.
