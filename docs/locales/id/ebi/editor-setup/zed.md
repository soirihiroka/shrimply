# Zed

Ekstensi Zed (`editor/crates/ebi/editors/zed`) terhubung langsung ke
`shrimply ebi lsp` melalui stdio. Untuk mengarahkan ke biner atau proyek kustom, tambahkan
ke `settings.json` milik Zed:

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

Bangun dan pasang secara lokal dari akar repositori:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
