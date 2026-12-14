# Wkład w projekt

Przed przesłaniem zmiany zapoznaj się z [warunkami współtworzenia](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md).

## Dokumentacja

Dokumentacja korzysta z wersji Bun przypiętej w `docs/package.json`. Zainstaluj
język Rust za pomocą rustup oraz zainstaluj Clang na potrzeby piaskownicy Ebi.
Proces budowania instaluje cel Rust WebAssembly i w razie potrzeby pobiera
przypięte narzędzie CLI wasm-bindgen na systemach Linux i macOS.

Z katalogu głównego repozytorium pobierz ikony używane w dokumentacji.

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

Z katalogu `docs/` uruchom `bun install --frozen-lockfile` oraz `bun run dev`,
aby uruchomić podgląd na żywo. Z katalogu głównego repozytorium polecenie
`make docs-check` weryfikuje odnośniki i kotwice oraz buduje `docs/build/`.

W przypadku Cloudflare Pages użyj katalogu głównego repozytorium, `make docs`
jako polecenia budowania oraz `docs/build` jako katalogu wyjściowego.
