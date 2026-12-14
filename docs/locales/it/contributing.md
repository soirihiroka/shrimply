# Contribuire

Leggi i [termini per i contributi](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md)
prima di inviare una modifica.

## Documentazione

La documentazione utilizza la versione di Bun fissata in `docs/package.json`.
Installa Rust tramite rustup e installa Clang per il playground di Ebi. La
build installa il target WebAssembly di Rust e scarica la CLI wasm-bindgen
fissata quando necessario su Linux e macOS.

Dalla radice del repository, esegui il checkout delle icone utilizzate dalla
documentazione.

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

Da `docs/`, esegui `bun install --frozen-lockfile` e `bun run dev` per
l'anteprima dal vivo. Dalla radice del repository, `make docs-check` convalida
i collegamenti e le ancore e genera `docs/build/`.

Per Cloudflare Pages, utilizza la radice del repository, `make docs` come
comando di build e `docs/build` come directory di output.
