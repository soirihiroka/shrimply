# VS Code

Ekstensi VS Code (`editor/crates/ebi/editors/vscode`) menyediakan penyorotan sintaks
TextMate `.ebi` dan terhubung ke `shrimply ebi lsp`.

* Klik ganda petunjuk sisipan tipe yang disimpulkan untuk menyisipkan anotasi `: Type`
  eksplisitnya.
* Atur `ebi.server.path` untuk menimpa jalur eksekusi, atau
  `ebi.server.arguments` (misalnya
  `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`) untuk menyematkan
  konteks proyek. Muat ulang jendela VS Code setelah mengubah pengaturan server.
* Ekstensi ini dinonaktifkan di ruang kerja yang tidak tepercaya.

Untuk membangun dan memasang VSIX secara lokal:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
