# VS Code

Die VS Code-Erweiterung (`editor/crates/ebi/editors/vscode`) bietet TextMate-Syntaxhervorhebung
für `.ebi` und verbindet sich mit `shrimply ebi lsp`.

* Doppelklicke auf einen abgeleiteten Typ-Inlay-Hinweis, um dessen explizite
  `: Type`-Annotation einzufügen.
* Setze `ebi.server.path`, um den Pfad zur ausführbaren Datei zu überschreiben, oder
  `ebi.server.arguments` (zum Beispiel
  `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`), um einen
  Projektkontext festzulegen. Lade das VS Code-Fenster nach dem Ändern der Server-Einstellungen neu.
* Die Erweiterung ist in nicht vertrauenswürdigen Workspaces deaktiviert.

Um die VSIX-Datei lokal zu bauen und zu installieren:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
