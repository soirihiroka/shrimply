# Ebi

Initialize the icon submodules before building:

```sh
git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
```

Run `make -C editor/crates/ebi check` to lint and test, or `make -C editor/crates/ebi web` to build the browser player (requires `wasm32-unknown-unknown`, `wasm-bindgen` matching `Cargo.lock`, Clang, and Bun).

See the [Ebi Quickstart](../../../docs/source/ebi/quickstart.md) and [Editor Setup](../../../docs/source/ebi/editor-setup.md).
