# Ebi

Initialize the icon submodules before building:

```sh
git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
```

Run `make -C editor/crates/ebi check` to lint and test, or `make -C editor/crates/ebi web` to build the browser player (requires `wasm32-unknown-unknown`, `wasm-bindgen` matching `Cargo.lock`, Clang, and Bun).

For [presentations](../../../docs/source/ebi/presenter.md), choose **Present** in the web preview. In a WASM host, call `player.show(evaluation, true)`, await `player.prepare_playback(0)`, then await `player.draw_page(index, elapsedMs)` on each animation frame until it returns true. Start each transition at zero elapsed milliseconds. Page indices run from zero to `player.page_count - 1`. Omit the elapsed time to jump to a stop. Call `player.show(evaluation)` to restore ordinary playback.

See the [Ebi Quickstart](../../../docs/source/ebi/quickstart.md) and [Editor Setup](../../../docs/source/ebi/editor-setup.md).
