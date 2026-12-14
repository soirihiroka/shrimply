# Ebi Geliştirme

Depo kök dizininden simge alt modüllerini başlatın ve Ebi çalışma alanını derleyin veya kontrol edin:

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

WebAssembly tarayıcı oynatıcısını `editor/crates/ebi/target/web` içine derlemek için `wasm32-unknown-unknown` hedefini, Clang'ı, Bun'ı ve `Cargo.lock` dosyasında sabitlenen `wasm-bindgen` sürümünü yükleyin, ardından `make -C editor/crates/ebi web` komutunu çalıştırın.

## Dahili görseller ve yazı tipleri

Ebi, üçüncü taraf simge kataloglarını ve matematik yazı tiplerini kendi açık kaynak lisansları altında paketler:

- **Microsoft Fluent UI System Icons** (MIT) — [Fluent UI System Icons lisansı](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) — [Material Symbols lisansı](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) ve **KaTeX matematik yazı tipleri** (SIL Open Font License 1.1) — bkz. [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
