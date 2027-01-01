# Ebi

Initialize the icon submodules before building:

```sh
git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
```

Run `make -C editor/crates/ebi check` to lint and test, or `make -C editor/crates/ebi web` to build the browser player (requires `wasm32-unknown-unknown`, `wasm-bindgen` matching `Cargo.lock`, Clang, and Bun).

The web preview automatically opens finite [presentations](../../../docs/source/ebi/presenter.md) with outer `page()` stops. In a WASM host, call `player.show(evaluation)` and check `player.page_count`. Zero means ordinary playback. For a deck, await `player.prepare_playback(0)`, then await `player.draw_page(index, elapsedMs)` on each animation frame until it returns true. Start each transition at zero elapsed milliseconds. Page indices start at zero. Omit elapsed time to jump to a stop. Hosts that need ordinary timeline rendering can use `player.show(evaluation, false)`.

See the [Ebi Quickstart](../../../docs/source/ebi/quickstart.md) and [Editor Setup](../../../docs/source/ebi/editor-setup.md).

## Procedural geometry

The [geometry guide](docs/geometry.md) covers mesh fields, curves, grooming, volume grids, simulation and GPU instancing. Start with [Meadow](examples/Meadow.ebi), [Braids](examples/Braids.ebi) or [Facets](examples/Facets.ebi).

## Audio

The [audio guide](docs/audio.md) covers synthesis, samples, mixing and adaptive arrangements. Render 48 kHz stereo WAV directly with the CLI. No audio device or GPU is required.

```sh
target/release/ebi audio examples/OdeToJoy.ebi --duration 39s --output OdeToJoy.wav
```
