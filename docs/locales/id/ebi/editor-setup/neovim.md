# Neovim

Integrasi Neovim mendukung berkas `.ebi` dan berkas `.sanim` lawas. Integrasi ini menggunakan
Neovim 0.11 atau lebih baru beserta klien LSP bawaannya.

## Pengaturan

Kloning repositori Shrimply dan tambahkan ini ke `init.lua`, menggunakan jalur
absolut ke checkout Anda.

```lua
vim.opt.runtimepath:prepend('/path/to/shrimply/editor/crates/ebi/editors/neovim')
vim.lsp.enable('ebi')
```

Tempatkan baris-baris ini sebelum perintah eksplisit `filetype on` atau
`filetype plugin indent on` apa pun di `init.lua`.

Pasang [Shrimply CLI](../../editor/cli.md) atau letakkan `ebi-lsp` mandiri
di `PATH`. Lihat [Pengaturan server bahasa](language-server.md) untuk perintah
pembangunan mandiri dan nilai proyek langsung. Buka berkas Ebi dan jalankan
`:checkhealth vim.lsp` untuk melihat apakah server sudah terpasang.

Untuk menimpa perintah, tambahkan baris berikut sebelum `vim.lsp.enable('ebi')`.
Hilangkan `--project` beserta jalurnya agar Shrimply menemukan proyek dari setiap
berkas yang disimpan.

```lua
vim.lsp.config('ebi', {
  cmd = { '/path/to/shrimply', 'ebi', 'lsp', '--project', '/path/to/project.shrimplydb' },
})
```

Untuk berkas eksekusi mandiri di lokasi kustom, gunakan
`cmd = { '/path/to/ebi-lsp' }`.

## Penyuntingan

Buffer Ebi menggunakan komentar `#` dan indentasi empat spasi. Server bahasa
menyediakan penyorotan semantik dan diagnostik. Tekan `K` untuk info arah kursor atau
`Ctrl-X Ctrl-O` dalam mode Insert untuk pelengkapan. Gunakan `:lua vim.lsp.buf.definition()`
untuk melompat ke definisi dan `:lua vim.lsp.buf.format()` untuk memformat buffer.
Untuk menampilkan petunjuk tipe yang disimpulkan pada buffer saat ini, jalankan
`:lua vim.lsp.inlay_hint.enable(true, { bufnr = 0 })`.
