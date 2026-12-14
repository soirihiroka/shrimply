# Sviluppo di Ebi

Dalla radice del repository, inizializza i sottomoduli delle icone e compila o verifica il workspace di Ebi:

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

Per compilare il player WebAssembly per browser in `editor/crates/ebi/target/web`, installa il target `wasm32-unknown-unknown`, Clang, Bun e la versione di `wasm-bindgen` fissata in `Cargo.lock`, quindi esegui `make -C editor/crates/ebi web`.

## Risorse grafiche e font inclusi

Ebi include cataloghi di icone e font matematici di terze parti sotto le rispettive licenze open source:

- **Microsoft Fluent UI System Icons** (MIT) — [Licenza di Fluent UI System Icons](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) — [Licenza di Material Symbols](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) e **font matematici KaTeX** (SIL Open Font License 1.1) — consulta [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
