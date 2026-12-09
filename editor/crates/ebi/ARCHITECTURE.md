# Ebi Architecture & Contributor Notes

Internal workspace layout, caching/performance architecture, headless Rust API,
and benchmark commands for Ebi contributors.

## Workspace crates

| Crate | Responsibility |
| --- | --- |
| `ebi-core` | Shared type/value model, checked rational arithmetic, scene tracks, relative layout, geometric verification |
| `ebi-data` | Bounded data decoding, Turso SQL, Tree-sitter grammars, and Rust text shaping |
| `ebi-editor` | Shared editor buffer, editing commands, find controls and layout, and native Ika surface |
| `ebi-lang` | Direct-source handwritten AST parser (no lexer/token stream), type checking, preparation, reflection, caching and hot-reload sessions |
| `ebi-render` | Ebi scene recordings, bounded caches, picking, and adaptation to Ika’s WebGPU pipeline |
| `ebi-web` | WebAssembly interpreter and direct WebGPU canvas presentation |
| `ebi-cli` | Headless commands and event-driven watch sessions |
| `ebi-runtime` | Source-driven preparation and retained sessions on desktop and Wasm, with a desktop filesystem watcher |
| `ebi-lsp` | Standalone Language Server Protocol binary over stdio |
| `ebi-presenter` | Native 2D deck presenter |

## Build, check, and benchmark commands

Run builds and checks outside the repository sandbox using `make`:

```sh
make -C editor/crates/ebi check
make -C editor/crates/ebi bench
make -C editor/crates/ebi headless-check      # verifies the native compiler without text and media features
make -C editor/crates/ebi web-check           # checks wasm32-unknown-unknown
make -C editor/crates/ebi headless-bench      # repeated duration edits over 10k-row data source
make -C editor/crates/ebi lsp-build
make -C editor/crates/ebi lsp-check
make -C editor/crates/ebi presenter-release
make -C editor/crates/ebi text-wrapping-check
make -C editor/crates/ebi edit-latency-bench
make -C editor/crates/ebi runtime-hot-bench
```

From the repository root, run additional Ebi performance checks with
`make -C editor/crates/ebi performance-check`. The same Makefile provides
`perf-reload-bench`, `demand-bench`, `hot-reload-memory-bench`, `plot-bench`,
and `markup-bench`.

## Browser build

Install the `wasm32-unknown-unknown` Rust target and the `wasm-bindgen` CLI
version pinned in [Cargo.lock](Cargo.lock). Install Clang and Bash for the
bundled Tree-sitter grammars and Bun to package the browser player.

```sh
rustup target add wasm32-unknown-unknown
make -C editor/crates/ebi web
bun -e 'Bun.serve({port:8080,fetch(req){const path=new URL(req.url).pathname;return new Response(Bun.file("editor/crates/ebi/target/web"+(path==="/"?"/index.html":path)))}})'
```

Open `http://localhost:8080` in a browser with WebGPU. For a deployment, serve
the generated files over HTTPS. The player runs the Rust interpreter and sends
frames directly to the canvas. The native and browser editors both send their
retained drawing commands to Ika's WebGPU renderer.

[Ika](../ika/src/lib.rs) uses Taffy to lay out boxes on desktop and in
WebAssembly. Parley uses HarfRust to shape text and Skrifa supplies the glyph
outlines. Ika tessellates outlines with Lyon and draws them with WebGPU. The HTML
player downloads Urbanist for default text, Noto Sans for fallback, and JetBrains
Mono for Code and the source editor. The bundle contains zero font files.

```ebi
let font = Font(["JetBrains Mono", "monospace"])
let label = Text("JetBrains Mono", font=font)
Animation(children=[label])
```

Use `Font("assets/typeface.ttf")` to load a TrueType or OpenType file from the
project. Use an ordered family list to select an installed or Google Fonts
family and give it a fallback. Native file-backed hosts use the shared HTTP
asset cache. Browser downloads are bounded and subject to the server's CORS
policy.

The Wasm `ebi-runtime::SourceRuntime` accepts a host-provided `Sources` reader.
The HTML `Player` supplies files through `set_source(path, bytes)`.
Call `load_with_fonts(entry)` to prepare the project and resolve downloads and
texture bakes, then `draw_async(milliseconds)` to present a frame. Embedders
can use synchronous `load` and `draw` for prepared resources, and can call
`Player.create(canvas, false)` to skip default font downloads when supplying
their own font files.
The optional third argument selects the viewport frame rate. The playground
estimates it from browser repaint timing, with 60 FPS as the fallback.

Desktop and browser share Turso queries and DataFrame operations, Tree-sitter
syntax trees, and Code wrapping, scrolling, and transitions. Code uses
the shared paragraph layout and composes ordinary Text, Box, and Line elements
from source ranges and styles. Both decode bitmaps with Ika, including AVIF,
WebP and JPEG XL, and render images, SVG paths, linear gradients, and 2D
texture bakes on the shared WebGPU renderer. Browser playback presents directly to the canvas.
When a texture bake needs pixels for subsequent Ebi code, the browser awaits
WebGPU readback. Desktop PNG and video export also use readback.

## Headless Rust API

This example uses the documented CLI scene from the repository root.

```rust
use std::collections::BTreeMap;
use ebi_lang::{Engine, FileSources, Reload, Session};

let sources = FileSources::new("docs/source/ebi/scenes").unwrap();
let mut engine = Engine::default();
let prepared = engine.prepare("hello.ebi", &sources, &BTreeMap::new()).unwrap();
assert!(!prepared.animation.layers.is_empty());

let mut session = Session::new("hello.ebi");
match session.poll(&sources) {
    Reload::Updated { revision, prepared, changed_elements } => {
        // Publish this complete revision to the host's playback system.
    }
    Reload::Failed { diagnostic, last_good_revision } => {
        // Display the diagnostic and mark the last-good animation as stale.
    }
    Reload::Unchanged => {}
}
```

## Preparation, caching, and runtime internals

- **Feature boundaries**: `ebi-lang` and `ebi-data` build with `default-features = false`, retaining parsing, type checking, data decoders, SQLite, syntax trees, checkpoints, and duration evaluation. Desktop runtime builds enable `native-text` and `media`. The Wasm runtime enables portable shaping, layout, and media without GTK, Pango, or Cairo.
- **Preparation modes**: `Engine::preparation` selects `Preparation::Full` (headless default; evaluates all bindings) or `Preparation::Demand` (interactive runtime; defers zero-time immutable `read`/`decode`/`query` expressions and unread signals until needed).
- **Checkpoints & persistent collections**: Parsed modules, pure expression results, decoded assets, and root-statement execution checkpoints are cached with independent entry and byte budgets. `imbl` maps/vectors share tree nodes; restoring a checkpoint does not copy large tables or geometry. Reference-counted payloads release ownership when dropped (no tracing GC).
- **Time map & diffing**: `Prepared::time_map` maps source spans to timeline ranges using compact winner runs and indexed periodic clocks bounded by `Limits::max_time_map_bytes`. `TimelineDiff` computes conservative visual invalidation intervals so layout and WebGPU recording caches preserve unchanged intervals across edits.
- **Frame output**: Readback and export draw from the retained recording on every request. The browser player and native presenter skip drawing while their current output already shows that recording. Browser hosts use `Player.resize` when the canvas backing size changes so the next draw refreshes the surface.
- **Background runtime**: `ebi-runtime::Runtime::open(path)` prepares on a worker and uses native filesystem notifications (debounced, no polling). `Runtime::snapshot()` never blocks on I/O on the caller thread. `set_waker` notifies the host outside state locks.
- **Grammar registry**: `ebi-data` exposes `Grammar::new`, `parse_with`, and native parser registration while keeping native Tree-sitter trees directly.
- **Performance diagnostics**: `P001` (per-statement interpreted operation budget), `P002` (preparation latency), `P003` (expensive SQLite query), `P004` (slow native bulk operation). Hard limits and thresholds are configured through `Limits` (including `Limits.max_native_work`).
