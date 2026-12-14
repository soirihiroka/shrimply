# Zed

Rozszerzenie dla Zed (`editor/crates/ebi/editors/zed`) łączy się bezpośrednio z
`shrimply ebi lsp` przez stdio. Aby wskazać niestandardowy plik binarny lub projekt, dodaj
do pliku `settings.json` edytora Zed:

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

Zbuduj i zainstaluj lokalnie z katalogu głównego repozytorium:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
