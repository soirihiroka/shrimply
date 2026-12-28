# Zed

L'estensione per Zed (`editor/crates/ebi/editors/zed`) si collega a `shrimply ebi lsp` tramite stdio.

## Installazione

Compila e installa l'estensione dalla radice del repository:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

Installa la [CLI di Shrimply](../../editor/cli.md) oppure posiziona il binario autonomo `ebi-lsp` in `PATH`; vedi [Language Server](language-server.md).

## Configurazione

Per puntare a un eseguibile personalizzato o fissare un contesto di progetto `.shrimplydb`, aggiungi al file `settings.json` di Zed:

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
