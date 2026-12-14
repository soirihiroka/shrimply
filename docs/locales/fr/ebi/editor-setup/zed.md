# Zed

L’extension Zed (`editor/crates/ebi/editors/zed`) se connecte directement à
`shrimply ebi lsp` via stdio. Pour pointer vers un binaire ou un projet personnalisé, ajoutez
dans le fichier `settings.json` de Zed :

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

Compilez et installez localement depuis la racine du dépôt :

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
