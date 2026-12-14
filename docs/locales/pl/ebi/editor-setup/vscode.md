# VS Code

Rozszerzenie dla VS Code (`editor/crates/ebi/editors/vscode`) zapewnia podświetlanie składni TextMate dla plików `.ebi`
oraz łączy się z `shrimply ebi lsp`.

* Kliknij dwukrotnie wywnioskowaną podpowiedź typu (inlay hint), aby wstawić jawną adnotację `: Type`.
* Ustaw `ebi.server.path`, aby nadpisać ścieżkę pliku wykonywalnego, lub
  `ebi.server.arguments` (na przykład
  `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`), aby przypiąć
  kontekst projektu. Przeładuj okno VS Code po zmianie ustawień serwera.
* Rozszerzenie jest wyłączone w niezaufanych przestrzeniach roboczych.

Aby zbudować i zainstalować VSIX lokalnie:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
