# Zed

Zed uzantısı (`editor/crates/ebi/editors/zed`), stdio üzerinden doğrudan `shrimply ebi lsp` sunucusuna bağlanır. Özel bir ikili dosyayı veya projeyi işaret etmek için Zed'in `settings.json` dosyasına ekleyin:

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

Depo kök dizininden yerel olarak derleyin ve yükleyin:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
