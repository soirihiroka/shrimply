# Berkontribusi

Baca [ketentuan kontribusi](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md)
sebelum mengirimkan perubahan.

## Dokumentasi

Dokumentasi menggunakan versi Bun yang disematkan di `docs/package.json`. Instal Rust
melalui rustup dan instal Clang untuk playground Ebi. Proses build akan menginstal
target Rust WebAssembly dan mengunduh wasm-bindgen CLI yang disematkan saat
diperlukan di Linux dan macOS.

Dari root repositori, lakukan check out ikon yang digunakan oleh dokumentasi.

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

Dari `docs/`, jalankan `bun install --frozen-lockfile` dan `bun run dev` untuk
pratinjau langsung. Dari root repositori, `make docs-check` memvalidasi
tautan dan jangkar serta membangun `docs/build/`.

Untuk Cloudflare Pages, gunakan root repositori, `make docs` sebagai perintah
build, dan `docs/build` sebagai direktori output.
