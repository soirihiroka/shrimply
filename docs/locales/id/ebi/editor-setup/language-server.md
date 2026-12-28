# Server Bahasa

Integrasi VS Code, Zed, dan Neovim memeriksa keberadaan
[Shrimply CLI](../../editor/cli.md) di `PATH`, `~/.local/bin/shrimply`, dan
lokasi aplikasi macOS standar sebelum beralih ke `ebi-lsp` mandiri di
`PATH`.

## Nilai proyek langsung saat diarahkan kursor

Saat menggunakan `shrimply ebi lsp`, mengarahkan kursor ke input `reflect(...)` di dalam berkas
`.ebi` yang tersimpan akan menampilkan nilai terpecahkan untuk setiap klip yang cocok di sesi
proyek Shrimply yang aktif. Proyek di direktori leluhur ditemukan
secara otomatis, atau teruskan `--project /path/to/project.shrimplydb` secara eksplisit.
Simpan buffer untuk melihat nilai langsung.

## Editor LSP lainnya

Editor apa pun dengan klien LSP stdio standar dapat menjalankan `shrimply ebi lsp` (atau
`ebi-lsp` mandiri yang dibangun dengan `make -C editor/crates/ebi lsp-build`).
