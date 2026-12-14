# Zed

La extensión de Zed (`editor/crates/ebi/editors/zed`) se conecta directamente a
`shrimply ebi lsp` mediante stdio. Para apuntar a un binario o proyecto personalizado, añade
a `settings.json` de Zed:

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

Compila e instala localmente desde la raíz del repositorio:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
