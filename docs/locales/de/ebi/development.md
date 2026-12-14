# Ebi-Entwicklung

Initialisiere im Stammverzeichnis des Repositories die Icon-Submodule und baue oder prüfe den Ebi-Workspace:

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

Um den WebAssembly-Browser-Player in `editor/crates/ebi/target/web` zu bauen, installiere das Target `wasm32-unknown-unknown`, Clang, Bun sowie die in `Cargo.lock` fixierte Version von `wasm-bindgen` und führe dann `make -C editor/crates/ebi web` aus.

## Mitgelieferte Grafiken und Schriftarten

Ebi bündelt Icon-Kataloge und Mathematik-Schriftarten von Drittanbietern unter ihren jeweiligen Open-Source-Lizenzen:

- **Microsoft Fluent UI System Icons** (MIT) — [Lizenz der Fluent UI System Icons](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) — [Lizenz der Material Symbols](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) und **KaTeX math fonts** (SIL Open Font License 1.1) — siehe [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
