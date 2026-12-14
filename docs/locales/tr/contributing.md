# Katkıda Bulunma

Bir değişiklik göndermeden önce [katkı koşullarını](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md)
okuyun.

## Belgeler

Belgeler, `docs/package.json` dosyasında sabitlenen Bun sürümünü kullanır. Ebi
deneme alanı (playground) için Rust'ı rustup üzerinden kurun ve Clang'i
yükleyin. Derleme işlemi, Linux ve macOS'ta gerektiğinde Rust WebAssembly
hedefini kurar ve sabitlenen wasm-bindgen CLI'ını indirir.

Depo kök dizininden, belgelerin kullandığı simgeleri edinin.

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

Canlı önizleme için `docs/` dizininden `bun install --frozen-lockfile` ve
`bun run dev` komutlarını çalıştırın. Depo kök dizininden `make docs-check`
komutu bağlantıları ve çapaları doğrular ve `docs/build/` dizinini derler.

Cloudflare Pages için depo kök dizinini, derleme komutu olarak `make docs`
komutunu ve çıktı dizini olarak `docs/build` dizinini kullanın.
