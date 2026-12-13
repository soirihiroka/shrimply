# Ebi Development

From the repository root, initialize icon submodules and build or check the Ebi workspace:

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

To build the WebAssembly browser player into `editor/crates/ebi/target/web`, install the `wasm32-unknown-unknown` target, Clang, Bun, and the `wasm-bindgen` version pinned in `Cargo.lock`, then run `make -C editor/crates/ebi web`.

## Bundled artwork and fonts

Ebi bundles third-party icon catalogs and math fonts under their respective open-source licenses:

- **Microsoft Fluent UI System Icons** (MIT) — [Fluent UI System Icons license](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) — [Material Symbols license](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) and **KaTeX math fonts** (SIL Open Font License 1.1) — see [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
