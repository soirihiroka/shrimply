# Mitwirken

Lies die [Beitragsbedingungen](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md), bevor du eine Änderung einreichst.

## Dokumentation

Die Dokumentation verwendet die in `docs/package.json` festgelegte Bun-Version. Installiere Rust über rustup sowie Clang für den Ebi-Playground. Der Build installiert das Rust-WebAssembly-Target und lädt bei Bedarf unter Linux und macOS die festgelegte wasm-bindgen-CLI herunter.

Checke vom Stammverzeichnis des Repositorys aus die von der Dokumentation verwendeten Icons aus.

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

Führe in `docs/` `bun install --frozen-lockfile` und `bun run dev` für die Live-Vorschau aus. Vom Stammverzeichnis des Repositorys aus prüft `make docs-check` Links und Anker und erstellt `docs/build/`.

Verwende für Cloudflare Pages das Stammverzeichnis des Repositorys, `make docs` als Build-Befehl und `docs/build` als Ausgabeverzeichnis.
