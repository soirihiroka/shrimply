# Pengembangan Ebi

Dari akar repositori, inisialisasi submodul ikon lalu bangun atau periksa ruang kerja Ebi:

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

Untuk membangun pemutar peramban WebAssembly ke `editor/crates/ebi/target/web`, pasang target `wasm32-unknown-unknown`, Clang, Bun, dan versi `wasm-bindgen` yang disematkan di `Cargo.lock`, lalu jalankan `make -C editor/crates/ebi web`.

## Karya seni dan fon bawaan

Ebi menyertakan katalog ikon dan fon matematika pihak ketiga di bawah lisensi sumber terbuka masing-masing:

- **Microsoft Fluent UI System Icons** (MIT) — [Lisensi Fluent UI System Icons](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) — [Lisensi Material Symbols](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) dan **fon matematika KaTeX** (SIL Open Font License 1.1) — lihat [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
