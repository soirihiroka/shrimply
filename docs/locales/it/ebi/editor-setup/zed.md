# Zed

L'estensione per Zed (`editor/crates/ebi/editors/zed`) si collega direttamente a
`shrimply ebi lsp` tramite stdio. Per puntare a un binario o a un progetto
personalizzato, aggiungi al file `settings.json` di Zed:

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

Compila e installa localmente dalla radice del repository:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
