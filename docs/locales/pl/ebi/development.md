# Rozwój Ebi

W katalogu głównym repozytorium zainicjuj podmoduły ikon i zbuduj lub sprawdź przestrzeń roboczą Ebi:

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

Aby zbudować odtwarzacz przeglądarkowy WebAssembly do `editor/crates/ebi/target/web`, zainstaluj cel `wasm32-unknown-unknown`, Clang, Bun oraz wersję `wasm-bindgen` przypiętą w `Cargo.lock`, a następnie uruchom `make -C editor/crates/ebi web`.

## Dołączone grafiki i czcionki

Ebi zawiera katalogi ikon oraz czcionki matematyczne firm trzecich na ich odpowiednich licencjach open-source:

- **Microsoft Fluent UI System Icons** (MIT) — [Licencja Fluent UI System Icons](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) — [Licencja Material Symbols](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) oraz **czcionki matematyczne KaTeX** (SIL Open Font License 1.1) — zobacz [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
