# Zed

Rozszerzenie dla Zed (`editor/crates/ebi/editors/zed`) łączy się z `shrimply ebi lsp` przez stdio.

## Instalacja

Zbuduj i zainstaluj rozszerzenie z katalogu głównego repozytorium:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

Zainstaluj [Shrimply CLI](../../editor/cli.md) lub umieść samodzielny plik `ebi-lsp` w `PATH`; zobacz [Serwer językowy](language-server.md).

## Konfiguracja

Aby wskazać własny plik wykonywalny lub przypiąć kontekst projektu `.shrimplydb`, dodaj do pliku `settings.json` w Zed:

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
