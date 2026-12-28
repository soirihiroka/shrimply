# VS Code

Rozszerzenie dla VS Code (`editor/crates/ebi/editors/vscode`) zapewnia podświetlanie składni dla plików `.ebi` oraz łączy się z `shrimply ebi lsp`. Rozszerzenie jest wyłączone w niezaufanych przestrzeniach roboczych.

## Instalacja

Zbuduj i zainstaluj VSIX lokalnie:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

Zainstaluj [Shrimply CLI](../../editor/cli.md) lub umieść samodzielny plik `ebi-lsp` w `PATH`; zobacz [Serwer językowy](language-server.md).

## Konfiguracja i edycja

- Kliknij dwukrotnie wywnioskowaną podpowiedź typu (inlay hint), aby wstawić jawną adnotację `: Type`.
- Ustaw `ebi.server.path`, aby nadpisać ścieżkę pliku wykonywalnego, lub `ebi.server.arguments` (na przykład `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`), aby przypiąć kontekst projektu, a następnie przeładuj okno VS Code.
