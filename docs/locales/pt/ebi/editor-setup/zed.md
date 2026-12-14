# Zed

A extensão do Zed (`editor/crates/ebi/editors/zed`) conecta-se diretamente a
`shrimply ebi lsp` via stdio. Para apontar para um binário ou projeto personalizado, adicione
ao `settings.json` do Zed:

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

Compile e instale localmente a partir da raiz do repositório:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
