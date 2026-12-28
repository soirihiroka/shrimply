# Zed

Ekstensi Zed (`editor/crates/ebi/editors/zed`) terhubung ke `shrimply ebi lsp` melalui stdio.

## Penyiapan

Bangun dan pasang ekstensi dari direktori akar repositori:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

Pasang [Shrimply CLI](../../editor/cli.md) atau letakkan `ebi-lsp` mandiri di `PATH`; lihat [Server Bahasa](language-server.md).

## Konfigurasi

Untuk mengarah ke file eksekusi kustom atau menyematkan konteks proyek `.shrimplydb`, tambahkan ke `settings.json` Zed:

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
