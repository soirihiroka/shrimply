# VS Code

Ekstensi VS Code (`editor/crates/ebi/editors/vscode`) menyediakan penyorotan sintaks `.ebi` dan terhubung ke `shrimply ebi lsp`. Ekstensi ini dinonaktifkan di ruang kerja yang tidak tepercaya.

## Penyiapan

Bangun dan pasang VSIX secara lokal:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

Pasang [Shrimply CLI](../../editor/cli.md) atau letakkan `ebi-lsp` mandiri di `PATH`; lihat [Server Bahasa](language-server.md).

## Konfigurasi dan penyuntingan

- Klik ganda petunjuk sisipan tipe yang disimpulkan untuk menyisipkan anotasi `: Type` eksplisitnya.
- Atur `ebi.server.path` untuk menimpa jalur eksekusi, atau `ebi.server.arguments` (seperti `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`) untuk menyematkan konteks proyek, lalu muat ulang jendela VS Code.
